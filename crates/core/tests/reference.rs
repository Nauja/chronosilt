use chronosilt_core::{Preset, Simulation, Tool, Viewport};

/// The website's simulation was first written in TypeScript. This hash is that of the sand it gave in Node.js
/// after the same 1500 steps, with the same random numbers and the same stirring: Rust gives the same bits.
///
/// If you change the rules on purpose, replace it with the new value.
#[test]
fn sand_is_identical_to_the_original_version() {
    let mut sim = Simulation::new(Viewport::new(800.0, 480.0), 42);
    sim.reset(Preset::SpontaneousWhirlpools, 350);
    for n in 1..=1500 {
        let moved = (n - 300) as f64;
        let (x, y) = (0.4 + moved * 0.01, 0.5 - moved * 0.005);
        match n {
            300 => sim.pointer_down(x, y),
            301..340 => _ = sim.pointer_move(x, y),
            _ => sim.pointer_up(),
        }
        sim.step();
    }
    let bytes = sim.field.iter().flat_map(|v| v.to_le_bytes());
    let hash = bytes.fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    assert_eq!(hash, 0x41c9a9e2a983ce6c);
}

#[test]
fn spawning_replaces_the_oldest_agents() {
    let mut sim = Simulation::new(Viewport::new(800.0, 480.0), 42);
    sim.settings.tool = Tool::Spawn;
    let near = |sim: &Simulation| sim.agents.iter().filter(|a| (a.x - 0.5).hypot(a.y - 0.5) < 0.02).count();

    sim.reset(Preset::BraidedHighway, 50);
    let second_batch = sim.agents[4].x;
    sim.pointer_down(0.5, 0.5);
    assert_eq!(sim.agents.len(), 50);
    assert_eq!(sim.agents[0].x, second_batch);
    for _ in 0..20 {
        sim.pointer_move(0.5, 0.5);
    }
    assert_eq!((sim.agents.len(), near(&sim)), (50, 50));

    // The limit follows the setting.
    sim.set_agent_count(80);
    sim.pointer_move(0.5, 0.5);
    assert_eq!(sim.agents.len(), 80);
    sim.set_agent_count(2);
    sim.pointer_move(0.5, 0.5);
    assert_eq!((sim.agents.len(), near(&sim)), (2, 2));
}
