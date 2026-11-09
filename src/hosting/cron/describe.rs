//! Human-readable English description of a cron schedule ("every day at 03:00"), for the CLI
//! and MCP. The web UI has its own localized copy of these rules.

use std::io;

use super::schedule::{DOW, Field, parse};

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
/// Longer lists are summarized instead of spelled out.
const MAX_TIMES: usize = 6;

/// `Some(n)` when the values are `min, min+n, ...` covering the whole range (`*/n`).
fn step(f: &Field, min: u32, max: u32) -> Option<u32> {
    let v: Vec<u32> = f.values.iter().copied().collect();
    if v.len() < 2 || v[0] != min {
        return None;
    }
    let n = v[1] - v[0];
    let regular = v.windows(2).all(|w| w[1] - w[0] == n);
    (regular && v.last().is_some_and(|last| last + n > max)).then_some(n)
}

fn single(f: &Field) -> Option<u32> {
    (f.values.len() == 1).then(|| *f.values.iter().next().expect("one value"))
}

fn list(f: &Field, name: impl Fn(u32) -> String) -> String {
    f.values
        .iter()
        .map(|v| name(*v))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Describes `expr`; fails like [`super::to_on_calendar`] on an invalid one.
pub fn describe(expr: &str) -> io::Result<String> {
    let f = parse(expr)?;
    let (m, h) = (&f.minute, &f.hour);
    // Phrases that already say how often they repeat within a day.
    let repeating = if m.all && h.all {
        Some("every minute".to_string())
    } else if let (Some(n), true) = (step(m, 0, 59), h.all) {
        Some(format!("every {n} minutes"))
    } else if let (Some(min), true) = (single(m), h.all) {
        Some(format!("every hour at :{min:02}"))
    } else if let (Some(min), Some(n)) = (single(m), step(h, 0, 23)) {
        Some(format!("every {n} hours at :{min:02}"))
    } else {
        None
    };
    let time = match (single(m), h.values.len()) {
        _ if repeating.is_some() => String::new(),
        (Some(min), n) if n <= MAX_TIMES => {
            let times = list(h, |hour| format!("{hour:02}:{min:02}"));
            format!("at {times}")
        }
        _ => {
            let minutes = if m.all {
                "every minute".to_string()
            } else {
                format!("at minute {}", list(m, |v| v.to_string()))
            };
            let hours = if h.all {
                String::new()
            } else {
                format!(" past hour {}", list(h, |v| v.to_string()))
            };
            format!("{minutes}{hours}")
        }
    };
    let weekdays = || {
        let names: Vec<u32> = f.dow.values.iter().copied().collect();
        if names == [1, 2, 3, 4, 5] {
            "weekdays".to_string()
        } else if names == [0, 6] {
            "weekends".to_string()
        } else {
            list(&f.dow, |d| DOW[d as usize].to_string())
        }
    };
    let days = match (f.dom.all, f.dow.all) {
        (true, true) => None,
        (true, false) => Some(format!("on {}", weekdays())),
        (false, true) => Some(format!(
            "on day {} of the month",
            list(&f.dom, |d| d.to_string())
        )),
        (false, false) => Some(format!(
            "on day {} of the month and on {}",
            list(&f.dom, |d| d.to_string()),
            weekdays()
        )),
    };
    let months = if f.month.all {
        String::new()
    } else {
        format!(
            " in {}",
            list(&f.month, |v| MONTHS[v as usize - 1].to_string())
        )
    };
    Ok(match repeating {
        Some(r) => match days {
            Some(d) => format!("{r} {d}{months}"),
            None => format!("{r}{months}"),
        },
        None => format!(
            "{} {time}{months}",
            days.unwrap_or_else(|| "every day".into())
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(e: &str) -> String {
        describe(e).unwrap()
    }

    #[test]
    fn common_schedules() {
        assert_eq!(d("* * * * *"), "every minute");
        assert_eq!(d("*/5 * * * *"), "every 5 minutes");
        assert_eq!(d("*/15 * * * *"), "every 15 minutes");
        assert_eq!(d("0 * * * *"), "every hour at :00");
        assert_eq!(d("@hourly"), "every hour at :00");
        assert_eq!(d("30 */6 * * *"), "every 6 hours at :30");
        assert_eq!(d("0 3 * * *"), "every day at 03:00");
        assert_eq!(d("@daily"), "every day at 00:00");
        assert_eq!(d("0 3,15 * * *"), "every day at 03:00, 15:00");
        assert_eq!(d("0 9 * * 1-5"), "on weekdays at 09:00");
        assert_eq!(d("0 10 * * 0,6"), "on weekends at 10:00");
        assert_eq!(d("@weekly"), "on Sun at 00:00");
        assert_eq!(d("0 0 1 * *"), "on day 1 of the month at 00:00");
        assert_eq!(d("@yearly"), "on day 1 of the month at 00:00 in Jan");
        assert_eq!(
            d("0 0 13 * 5"),
            "on day 13 of the month and on Fri at 00:00"
        );
        assert_eq!(d("*/10 * * * 1"), "every 10 minutes on Mon");
    }

    #[test]
    fn irregular_lists() {
        assert_eq!(d("5,35 2 * * *"), "every day at minute 5, 35 past hour 2");
        assert_eq!(d("* 2 * * *"), "every day every minute past hour 2");
        assert_eq!(
            d("0 0-23/2 * * *"),
            "every 2 hours at :00",
            "steps from the range start"
        );
        assert_eq!(d("10-20/5 * * * *"), "every day at minute 10, 15, 20");
    }

    #[test]
    fn invalid_is_an_error() {
        assert!(describe("nope").is_err());
        assert!(describe("@reboot").is_err());
    }
}
