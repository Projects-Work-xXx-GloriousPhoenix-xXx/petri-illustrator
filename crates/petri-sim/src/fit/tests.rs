use super::*;
use crate::rng::Rng;

fn sample(law: &Delay, n: usize, seed: u64) -> Vec<f64> {
    let mut rng = Rng::new(seed);
    (0..n).map(|_| law.sample(&mut || rng.unit())).collect()
}

#[test]
fn the_functions_are_those_of_the_tables() {
    assert!((ln_gamma(5.0) - 24.0_f64.ln()).abs() < 1e-12);
    assert!((ln_gamma(0.5) - std::f64::consts::PI.sqrt().ln()).abs() < 1e-10);
    let normal = Delay::Normal {
        mean: 0.0,
        deviation: 1.0,
    };
    for (x, p) in [(0.0, 0.5), (1.96, 0.975_002), (-1.0, 0.158_655)] {
        assert!(
            (below(&Law::Delay(normal.clone()), x) - p).abs() < 1e-6,
            "{x}"
        );
    }
    // The 95 % points of χ² with 1, 10 and 40 degrees of freedom.
    for (degrees, x) in [(1.0, 3.841_459), (10.0, 18.307_038), (40.0, 55.758_479)] {
        assert!((gamma_part(degrees / 2.0, x / 2.0) - 0.95).abs() < 1e-6);
    }
    // An Erlang law of two phases: 1 − e^−2x (1 + 2x).
    let erlang = Delay::Erlang {
        mean: 1.0,
        shape: 2,
    };
    let exact = 1.0 - (-3.0_f64).exp() * 4.0;
    assert!((below(&Law::Delay(erlang), 1.5) - exact).abs() < 1e-12);
}

#[test]
fn densities_add_up_to_one() {
    for law in [
        Delay::Exponential { mean: 2.0 },
        Delay::Normal {
            mean: 9.0,
            deviation: 1.5,
        },
        Delay::Uniform {
            mean: 5.0,
            spread: 2.0,
        },
        Delay::Erlang {
            mean: 4.0,
            shape: 5,
        },
    ]
    .map(Law::Delay)
    .into_iter()
    .chain([
        Law::Gamma {
            mean: 4.0,
            shape: 2.5,
        },
        Law::Lognormal {
            mean: 1.0,
            deviation: 0.4,
        },
        Law::Weibull {
            scale: 3.0,
            shape: 1.7,
        },
    ]) {
        let sum: f64 = (0..40_000)
            .map(|i| density(&law, f64::from(i) / 1000.0))
            .sum();
        assert!((sum / 1000.0 - 1.0).abs() < 0.001, "{law:?}: {sum}");
    }
}

#[test]
fn the_law_the_values_are_of_is_found_with_its_parameters() {
    for (law, name) in [
        (Delay::Exponential { mean: 3.0 }, "exponential"),
        (
            Delay::Normal {
                mean: 20.0,
                deviation: 3.0,
            },
            "normal",
        ),
        (
            Delay::Uniform {
                mean: 7.0,
                spread: 2.0,
            },
            "uniform",
        ),
        (
            Delay::Erlang {
                mean: 6.0,
                shape: 3,
            },
            "erlang",
        ),
    ] {
        let found = fit(&sample(&law, 5000, 11));
        let best = &found[0];
        let Law::Delay(own) = &best.law else {
            panic!("{name}: {found:?}");
        };
        assert_eq!(
            std::mem::discriminant(own),
            std::mem::discriminant(&law),
            "{name}: {found:?}"
        );
        let another = found[1].fits() && matches!(found[1].law, Law::Delay(_));
        assert!(best.fits() && !another, "{name}: {found:?}");
        assert!((own.mean() / law.mean() - 1.0).abs() < 0.05);
        if let Delay::Erlang { shape, .. } = own {
            assert_eq!(*shape, 3);
        }
    }
}

#[test]
fn laws_no_delay_has_are_found_too() {
    let near = |a: f64, b: f64| (a / b - 1.0).abs() < 0.06;
    // Both by turning the distribution function round.
    let values = |of: &dyn Fn(f64) -> f64| -> Vec<f64> {
        let mut rng = Rng::new(5);
        (0..5000).map(|_| of(rng.unit())).collect()
    };
    let weibull = fit(&values(&|u| 3.0 * (-(1.0 - u).ln()).powf(1.0 / 2.5)));
    assert!(
        matches!(weibull[0].law, Law::Weibull { scale, shape }
            if near(scale, 3.0) && near(shape, 2.5) && weibull[0].fits()),
        "{weibull:?}"
    );
    let normal = Delay::Normal {
        mean: 2.0,
        deviation: 0.7,
    };
    let logs = sample(&normal, 5000, 3);
    let lognormal = fit(&logs.iter().map(|l| l.exp()).collect::<Vec<_>>());
    assert!(
        matches!(lognormal[0].law, Law::Lognormal { mean, deviation }
            if near(mean, 2.0) && near(deviation, 0.7) && lognormal[0].fits()),
        "{lognormal:?}"
    );
    // The sum of an Erlang time and half a one: of shape 2.5.
    let (long, half) = (
        sample(
            &Delay::Erlang {
                mean: 2.0,
                shape: 2,
            },
            5000,
            7,
        ),
        sample(&normal_around_ten(), 5000, 8),
    );
    let sums: Vec<f64> = long
        .iter()
        .zip(&half)
        .map(|(a, z)| a + (z - 10.0).powi(2) / 2.0)
        .collect();
    let gamma = fit(&sums);
    assert!(
        matches!(gamma[0].law, Law::Gamma { mean, shape }
            if near(mean, 2.5) && near(shape, 2.5) && gamma[0].fits()),
        "{gamma:?}"
    );
}

/// Around 10, as a delay is never below zero.
fn normal_around_ten() -> Delay {
    Delay::Normal {
        mean: 10.0,
        deviation: 1.0,
    }
}

/// Of a true law the test refuses about one sample of twenty, no more.
#[test]
fn a_true_law_is_refused_as_seldom_as_the_level_says() {
    let law = Delay::Exponential { mean: 1.0 };
    let refused = (0..400)
        .filter(|&seed| {
            let found = fit(&sample(&law, 500, seed));
            let own = |f: &&Fitted| matches!(f.law, Law::Delay(Delay::Exponential { .. }));
            !found.iter().find(own).unwrap().fits()
        })
        .count();
    assert!((8..=36).contains(&refused), "{refused} of 400");
}

#[test]
fn values_that_say_nothing_get_no_law() {
    assert!(fit(&[1.0; 100]).is_empty());
    assert!(fit(&sample(&Delay::Exponential { mean: 1.0 }, FEWEST - 1, 1)).is_empty());
}
