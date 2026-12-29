use std::sync::Mutex;

use serde_json::{Value, json};

use crate::frame::median;
use crate::store;
use crate::tables::tone as set;

static WRITING: Mutex<()> = Mutex::new(());
const WIDTH: usize = set::WIDTH as usize;
const WHOLE: usize = 2 * WIDTH;

fn spin(real: &mut [f64], turned: &mut [f64]) {
    let many = real.len();
    let bits = many.trailing_zeros();
    for at in 0..many {
        let other = at.reverse_bits() >> (usize::BITS - bits);
        if at < other {
            real.swap(at, other);
            turned.swap(at, other);
        }
    }
    let mut size = 2;
    while size <= many {
        let half = size / 2;
        for step in 0..half {
            let (sin, cos) = (-2.0 * std::f64::consts::PI * step as f64 / size as f64).sin_cos();
            for low in (step..many).step_by(size) {
                let high = low + half;
                let (a, b) = (real[high] * cos - turned[high] * sin, real[high] * sin + turned[high] * cos);
                (real[high], turned[high]) = (real[low] - a, turned[low] - b);
                real[low] += a;
                turned[low] += b;
            }
        }
        size *= 2;
    }
}

fn percentile(values: &[f64], part: f64) -> f64 {
    let mut held = values.to_vec();
    held.sort_by(f64::total_cmp);
    let at = part / 100.0 * (held.len() - 1) as f64;
    let low = at.floor() as usize;
    held[low] + (held[(low + 1).min(held.len() - 1)] - held[low]) * (at - low as f64)
}

fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len() as f64
}

pub fn measure(audio: &[f32]) -> Option<Vec<f64>> {
    let audio = &audio[audio.len().saturating_sub((set::RATE * set::LONGEST) as usize)..];
    if audio.len() < WIDTH * 4 {
        return None;
    }
    let window: Vec<f64> = (0..WIDTH).map(|at| 0.5 - 0.5 * (2.0 * std::f64::consts::PI * at as f64 / (WIDTH - 1) as f64).cos()).collect();
    let (mut loud, mut strong, mut pitches, mut brights) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for piece in audio.windows(WIDTH).step_by(set::HOP as usize) {
        let mut real: Vec<f64> = piece.iter().zip(&window).map(|(one, shape)| *one as f64 * shape).chain(std::iter::repeat_n(0.0, WIDTH)).collect();
        let mut turned = vec![0.0; WHOLE];
        spin(&mut real, &mut turned);
        let mut power: Vec<f64> = real.iter().zip(&turned).map(|(a, b)| a * a + b * b).collect();
        let height = |at: usize| at as f64 * set::RATE as f64 / WHOLE as f64;
        let within = |low: f64, high: f64| (0..=WIDTH).filter(|at| height(*at) > low && height(*at) < high).map(|at| power[at]).sum::<f64>();
        brights.push((within(1000.0, 4000.0) + 1e-9).ln() - (within(-1.0, 1000.0) + 1e-9).ln());
        let mut turned = vec![0.0; WHOLE];
        spin(&mut power, &mut turned);
        let echo = |at: usize| power[at] / WHOLE as f64;
        loud.push((echo(0) + 1e-9).ln());
        let best = (40..260).map(|at| (at, echo(at) / (echo(0) + 1e-9))).fold((40, f64::MIN), |best, one| if one.1 > best.1 { one } else { best });
        strong.push(best.1);
        pitches.push(12.0 * (set::RATE as f64 / best.0 as f64 / 100.0).log2());
    }
    let level = percentile(&loud, 95.0) - 5.0;
    let speaking: Vec<bool> = loud.iter().map(|one| *one > level).collect();
    let voiced: Vec<usize> = (0..loud.len()).filter(|at| speaking[*at] && strong[*at] > 0.45).collect();
    if voiced.len() < 5 {
        return None;
    }
    let pitch: Vec<f64> = voiced.iter().map(|at| pitches[*at]).collect();
    let said: Vec<f64> = loud.iter().zip(&speaking).filter(|(_, on)| **on).map(|(one, _)| *one).collect();
    let usual = mean(&said);
    let spread = mean(&said.iter().map(|one| (one - usual).powi(2)).collect::<Vec<_>>()).sqrt();
    let bright: Vec<f64> = voiced.iter().map(|at| brights[*at]).collect();
    let found = [
        usual,
        spread,
        median(pitch.clone()),
        percentile(&pitch, 90.0) - percentile(&pitch, 10.0),
        mean(&pitch[pitch.len() - 5..]) - mean(&pitch),
        mean(&bright),
        voiced.len() as f64 / said.len() as f64,
        said.len() as f64 / loud.len() as f64,
        audio.len() as f64 / set::RATE as f64,
    ];
    Some(found.iter().map(|value| (value * 1000.0).round() / 1000.0).collect())
}

pub fn note(numbers: Option<&[f64]>, for_me: bool) {
    let Some(numbers) = numbers else { return };
    let _held = WRITING.lock().unwrap();
    let place = store::at("tone.json");
    let mut rows: Vec<Value> = store::read_json(&place)["rows"].as_array().cloned().unwrap_or_default();
    rows.push(Value::Array([json!(i32::from(for_me))].into_iter().chain(numbers.iter().map(|one| json!(one))).collect()));
    rows.drain(..rows.len().saturating_sub(set::KEPT as usize));
    store::write_json(&place, &json!({ "rows": rows }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_steady_voice_has_a_steady_pitch() {
        let audio: Vec<f32> = (0..32000).map(|at| (at as f32 * 200.0 * 2.0 * std::f32::consts::PI / 16000.0).sin() * 0.3).collect();
        let found = measure(&audio).unwrap();
        assert!((found[2] - 12.0).abs() < 0.2, "{found:?}");
        assert!(found[3] < 0.2 && found[8] == 2.0);
        assert!(measure(&audio[..100]).is_none());
    }
}
