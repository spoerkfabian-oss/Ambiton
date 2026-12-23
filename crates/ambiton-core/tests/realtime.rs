//! Proves the audio-thread code path never touches the heap, and that live
//! playback matches the offline render.

use ambiton_core::engine::engine;
use ambiton_core::patch::{Category, Patch};
use ambiton_core::render::render;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

thread_local!(static HEAP_CALLS: Cell<usize> = const { Cell::new(0) });

struct Counting;

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        HEAP_CALLS.with(|c| c.set(c.get() + 1));
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        HEAP_CALLS.with(|c| c.set(c.get() + 1));
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn heap_calls(f: impl FnOnce()) -> usize {
    let before = HEAP_CALLS.with(Cell::get);
    f();
    HEAP_CALLS.with(Cell::get) - before
}

const SR: f32 = 48_000.0;

#[test]
fn the_counter_detects_allocations() {
    assert!(heap_calls(|| drop(std::hint::black_box(Box::new(1u64)))) >= 2);
}

#[test]
fn engine_never_allocates() {
    let (mut control, mut engine) = engine(SR, 1.0);
    let mut block = [[0.0; 2]; 256];
    let all = Category::ALL
        .into_iter()
        .flat_map(|c| (0..c.variants().len() as u8).map(move |v| (c, v)));
    for (category, variant) in all {
        // More triggers than voices, so stealing is covered too.
        for seed in 0..20 {
            assert!(control.play(Patch {
                category,
                variant,
                seed,
                ..Patch::default()
            }));
            assert_eq!(heap_calls(|| engine.process(&mut block)), 0);
        }
        assert!(control.tune([0.9; 5]));
        // Run past the end of the sound.
        for _ in 0..1_500 {
            assert_eq!(heap_calls(|| engine.process(&mut block)), 0);
        }
        assert!(control.stop());
        assert_eq!(heap_calls(|| engine.process(&mut block)), 0);
    }
}

#[test]
fn playback_matches_render_for_any_block_size() {
    let patch = Patch::default();
    let expected = render(&patch, SR);
    for size in [1, 37, 512] {
        let (mut control, mut engine) = engine(SR, 1.0);
        control.play(patch);
        let mut got = Vec::new();
        while got.len() < expected.len() {
            let mut block = vec![[9.0; 2]; size];
            engine.process(&mut block);
            got.extend(block);
        }
        assert_eq!(&got[..expected.len()], &expected[..]);
        assert!(got[expected.len()..].iter().all(|f| *f == [0.0; 2]));
    }
}

#[test]
fn stop_fades_to_silence_without_a_jump() {
    let (mut control, mut engine) = engine(SR, 1.0);
    // Metal rings long enough to be stopped mid-sound.
    control.play(Patch {
        variant: 2,
        ..Patch::default()
    });
    let mut block = [[0.0; 2]; 480];
    engine.process(&mut block);
    control.stop();
    engine.process(&mut block);
    assert!(block[0] != [0.0; 2]);
    assert!(block[390..].iter().all(|f| *f == [0.0; 2]));
}

#[test]
fn retriggering_never_exceeds_a_single_sound() {
    // Overlapping hits used to add up beyond full scale and crackle.
    for variant in 0..Category::Impacts.variants().len() as u8 {
        let mut patch = Patch {
            variant,
            ..Patch::default()
        };
        let mut loudest: f32 = 0.0;
        let mut single: f32 = 0.0;
        let (mut control, mut engine) = engine(SR, 1.0);
        let mut block = [[0.0; 2]; 64];
        for i in 0..400 {
            if i % 7 == 0 {
                patch.params[0] = i as f32 / 400.0;
                control.play(patch);
                single = single.max(ambiton_core::render::peak(&render(&patch, SR)));
            }
            engine.process(&mut block);
            loudest = loudest.max(ambiton_core::render::peak(&block));
        }
        assert!(loudest <= single, "{variant}: {loudest} > {single}");
    }
}

#[test]
fn a_full_queue_is_reported() {
    let (mut control, _engine) = engine(SR, 1.0);
    let accepted = (0..1_000)
        .filter(|_| control.play(Patch::default()))
        .count();
    assert_eq!(accepted, 64);
}

#[test]
fn the_engine_fits_on_a_small_stack() {
    // The Windows main thread has 1 MB, shared with the whole interface.
    let run = || {
        let (mut control, engine) = engine(SR, 1.0);
        let mut callback = Box::new(engine);
        for category in Category::ALL {
            for variant in 0..category.variants().len() as u8 {
                assert!(control.play(Patch {
                    category,
                    variant,
                    ..Patch::default()
                }));
                callback.process(&mut [[0.0; 2]; 64]);
            }
        }
    };
    let thread = std::thread::Builder::new().stack_size(256 * 1024);
    thread.spawn(run).unwrap().join().unwrap();
    assert!(size_of::<ambiton_core::engine::Engine>() < 1_024);
    assert!(size_of::<ambiton_core::voice::Voice>() < 64 * 1_024);
}
