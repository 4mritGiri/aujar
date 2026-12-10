use super::*;

const SIZE: (f32, f32) = (720.0, 480.0);
const DT: f32 = 1.0 / 30.0;

fn world(sky: Sky, intensity: Intensity) -> World {
    World::new(sky, true, intensity, 42).unwrap_or_else(|| panic!("{sky:?} has weather"))
}

fn run(world: &mut World, seconds: f32, push: (f32, f32)) {
    for _ in 0..(seconds / DT) as u32 {
        world.step(DT, SIZE, push);
    }
}

fn all_finite(world: &World) -> bool {
    world.marks().iter().all(|mark| match mark {
        Mark::Line { from, to, .. } => [from.0, from.1, to.0, to.1].iter().all(|v| v.is_finite()),
        Mark::Disc { center, radius, .. } => {
            center.0.is_finite() && center.1.is_finite() && radius.is_finite()
        }
        Mark::Polyline { points, .. } | Mark::Ground { edge: points, .. } => {
            points.iter().all(|(x, y)| x.is_finite() && y.is_finite())
        }
        _ => true,
    })
}

#[test]
fn only_falling_weather_is_simulated() {
    assert!(World::new(Sky::Clear, true, Intensity::Moderate, 1).is_none());
    assert!(World::new(Sky::Fog, false, Intensity::Heavy, 1).is_none());
    assert!(World::new(Sky::Storm, false, Intensity::Heavy, 1).is_some());
}

#[test]
fn rain_reaches_terminal_speed_and_slants_with_the_wind() {
    let fall = terminal(Fall::Rain, true);
    let mut velocity = (0.0, 0.0);

    for _ in 0..120 {
        velocity = drag(
            velocity,
            (100.0, 0.0),
            (0.0, FALL_ACCEL),
            FALL_ACCEL / fall,
            DT,
        );
    }

    assert!((velocity.1 - fall).abs() < 1.0, "{velocity:?}");
    assert!((velocity.0 - 100.0).abs() < 1.0);
    assert!(wind(Fall::Rain, Intensity::Violent, 3.0) > wind(Fall::Rain, Intensity::Light, 3.0));
}

#[test]
fn water_keeps_rising_for_as_long_as_it_rains() {
    let mut rain = world(Sky::Rain, Intensity::Moderate);

    run(&mut rain, 60.0, (0.0, 0.0));

    let after_a_minute = rain.water_level();

    run(&mut rain, 120.0, (0.0, 0.0));

    // No fixed limit: three minutes of rain is well past the old 12 px.
    assert!(
        rain.water_level() > after_a_minute * 2.5,
        "{after_a_minute} → {}",
        rain.water_level()
    );
    assert!(rain.water_level() > 12.0 * 3.0);
    assert!(all_finite(&rain));
}

#[test]
fn heavier_rain_rises_faster_and_snow_piles_up() {
    let mut light = world(Sky::Rain, Intensity::Light);
    let mut heavy = world(Sky::Rain, Intensity::Heavy);
    let mut snow = world(Sky::Snow, Intensity::Moderate);

    for world in [&mut light, &mut heavy, &mut snow] {
        run(world, 30.0, (0.0, 0.0));
    }

    assert!(heavy.water_level() > light.water_level() * 2.0);
    assert!(snow.snow_level() > 5.0);
    assert_eq!(snow.water_level(), 0.0);
}

#[test]
fn it_stops_when_the_area_is_nearly_full() {
    let mut rain = world(Sky::Rain, Intensity::Violent);

    rain.step(DT, SIZE, (0.0, 0.0));
    rain.water.rain(SIZE.1 * FULL);
    run(&mut rain, 5.0, (0.0, 0.0));

    assert!(rain.water_level() < SIZE.1 * FULL + 1.0);
}

#[test]
fn shaking_the_window_sloshes_the_water_and_the_snow() {
    for sky in [Sky::Rain, Sky::Snow] {
        let mut weather = world(sky, Intensity::Heavy);

        run(&mut weather, 40.0, (0.0, 0.0));

        // Flung to the left: the contents are pushed right.
        run(&mut weather, 0.3, (12_000.0, 0.0));

        let columns = match sky {
            Sky::Snow => weather.pile.columns().clone(),
            _ => weather.water.columns().clone(),
        };
        let n = columns.depth.len();
        let left: f32 = columns.depth[..n / 4].iter().sum();
        let right: f32 = columns.depth[n - n / 4..].iter().sum();

        assert!(right > left * 1.3, "{sky:?}: {left} vs {right}");

        // Violent shaking never breaks anything.
        for frame in 0..120 {
            let push = if frame % 10 < 5 {
                (30_000.0, -30_000.0)
            } else {
                (-30_000.0, 30_000.0)
            };

            weather.step(DT, SIZE, push);
        }

        assert!(all_finite(&weather), "{sky:?}");
    }
}

#[test]
fn the_same_seed_gives_the_same_weather() {
    let mut a = world(Sky::Storm, Intensity::Heavy);
    let mut b = world(Sky::Storm, Intensity::Heavy);

    run(&mut a, 3.0, (500.0, 0.0));
    run(&mut b, 3.0, (500.0, 0.0));

    assert_eq!(a.marks(), b.marks());
}

#[test]
fn resizing_keeps_the_water() {
    let mut rain = world(Sky::Rain, Intensity::Heavy);

    run(&mut rain, 20.0, (0.0, 0.0));

    let volume = rain.water.columns().volume();

    rain.step(DT, (400.0, 300.0), (0.0, 0.0));
    assert!(rain.water.columns().volume() >= volume * 0.99);
    assert!(all_finite(&rain));

    rain.step(DT, (0.0, 0.0), (0.0, 0.0));
    rain.step(f32::NAN, SIZE, (f32::NAN, f32::INFINITY));
    assert!(all_finite(&rain));
}

#[test]
fn alphas_stay_in_range() {
    for sky in [Sky::Rain, Sky::Drizzle, Sky::Snow, Sky::Storm] {
        let mut weather = world(sky, Intensity::Violent);

        for frame in 0..90 {
            weather.step(
                DT,
                SIZE,
                if frame < 40 {
                    (20_000.0, 0.0)
                } else {
                    (0.0, 0.0)
                },
            );

            for mark in weather.marks() {
                let alpha = match mark {
                    Mark::Line { alpha, .. }
                    | Mark::Disc { alpha, .. }
                    | Mark::Ellipse { alpha, .. }
                    | Mark::Cloud { alpha, .. }
                    | Mark::Ground { alpha, .. }
                    | Mark::Polyline { alpha, .. }
                    | Mark::Flash { alpha } => alpha,
                };

                assert!((0.0..=1.0).contains(&alpha), "{sky:?} {alpha}");
            }
        }
    }
}
