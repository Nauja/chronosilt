//! Which collisions are reported.

use chronosilt_core::{Preset, Simulation, Viewport};

/// Collisions reported during this many steps.
fn hits(simulation: &mut Simulation, steps: usize) -> usize {
    (0..steps).map(|_| simulation.step().len()).sum()
}

fn simulation(radius: f64) -> Simulation {
    let mut simulation = Simulation::new(Viewport::new(1400.0, 800.0), 1);
    simulation.settings.collisions.radius = radius;
    simulation.reset(Preset::SpontaneousWhirlpools, 350);
    simulation
}

#[test]
fn a_larger_radius_reports_fewer_collisions() {
    let [small, medium, large] = [0.05, 0.15, 0.5].map(|radius| hits(&mut simulation(radius), 600));
    assert!(small > medium * 2 && medium > large * 2 && large > 0, "{small}, {medium}, {large}");
}

#[test]
fn collisions_of_a_smaller_radius_do_not_silence_a_larger_one() {
    let mut simulation = simulation(0.05);
    assert!(hits(&mut simulation, 200) > 100);
    simulation.settings.collisions.radius = 0.15;
    simulation.reset(Preset::SpontaneousWhirlpools, 350);
    assert!(hits(&mut simulation, 200) > 10);
}

#[test]
fn a_larger_angle_reports_fewer_collisions() {
    // Skips the start, where agents go in all directions.
    let [small, medium, large] = [20.0, 50.0, 90.0].map(|angle| {
        let mut simulation = simulation(0.15);
        simulation.settings.collisions.angle = f64::to_radians(angle);
        hits(&mut simulation, 600);
        hits(&mut simulation, 1200)
    });
    assert!(small > medium * 2 && medium > large * 2 && large > 0, "{small}, {medium}, {large}");
}
