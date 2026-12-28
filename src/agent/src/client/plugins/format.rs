pub fn grouped(value: i64) -> String {
    let digits = value.unsigned_abs().to_string();
    let groups: Vec<&str> = digits
        .as_bytes()
        .rchunks(3)
        .rev()
        .filter_map(|group| std::str::from_utf8(group).ok())
        .collect();
    let sign = if value < 0 { "-" } else { "" };
    format!("{sign}{}", groups.join(","))
}

pub fn short(value: i64) -> String {
    let (unit, sign) = match value.abs() {
        1_000_000_000.. => (1_000_000_000.0, "B"),
        1_000_000.. => (1_000_000.0, "M"),
        10_000.. => (1000.0, "K"),
        _ => return grouped(value),
    };
    let tenths = (value as f64 / unit * 10.0).trunc() / 10.0;
    format!("{tenths}{sign}")
}

pub fn compact(value: i64, decimals: u32) -> String {
    let (unit, sign) = match value {
        ..1000 => return value.to_string(),
        1000..1_000_000 => (1000, "K"),
        1_000_000..1_000_000_000 => (1_000_000, "M"),
        _ => (1_000_000_000, "B"),
    };
    let rest = value % unit / (unit / 10_i64.pow(decimals));
    if rest == 0 {
        return format!("{}{sign}", value / unit);
    }
    let digits = decimals as usize;
    format!("{}.{rest:0digits$}{sign}", value / unit)
}

pub fn tracked(value: i64) -> String {
    match value {
        ..0 => "0".into(),
        0..100_000 => grouped(value),
        100_000..1_000_000 => format!("{}.{:02}k", value / 1000, value % 1000 / 10),
        1_000_000..10_000_000 => format!("{}.{}k", grouped(value / 1000), value % 1000 / 100),
        10_000_000..100_000_000 => {
            format!("{}.{:03}M", value / 1_000_000, value % 1_000_000 / 1000)
        }
        _ => "99.999M".into(),
    }
}

pub fn scored(value: i32) -> String {
    match value {
        1_000_000_000.. => format!("{}B", value / 1_000_000_000),
        1_000_000.. => format!("{}M", value / 1_000_000),
        10_000.. => format!("{}K", value / 1000),
        _ => value.to_string(),
    }
}

pub fn duration(seconds: i64) -> String {
    let (hours, minutes) = (seconds / 3600, seconds / 60 % 60);
    if hours >= 100 {
        return format!("{} hours", grouped(hours));
    }
    format!("{hours}:{minutes:02}:{:02}", seconds % 60)
}

pub fn shortened(name: &str, letters: usize) -> String {
    if name.chars().count() <= letters {
        return name.to_owned();
    }
    let kept: String = name.chars().take(letters.saturating_sub(3)).collect();
    format!("{}...", kept.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_stay_short() {
        assert_eq!(
            [0, -999, 1000, -13_034_431].map(grouped),
            ["0", "-999", "1,000", "-13,034,431"]
        );
        assert_eq!(
            [99_999, 123_456, 1_290_000, 2_000_000_000].map(short),
            ["99.9K", "123.4K", "1.2M", "2B"]
        );
        assert_eq!(
            [0, 3_725, 7_200_000].map(duration),
            ["0:00:00", "1:02:05", "2,000 hours"]
        );
    }

    #[test]
    fn long_names_are_shortened() {
        assert_eq!(shortened("Goblin", 18), "Goblin");
        assert_eq!(shortened("Hallowed Sepulchre", 17), "Hallowed Sepul...");
    }

    #[test]
    fn numbers_look_like_the_games() {
        assert_eq!(
            [-1, 38_290, 322_524, 1_723_054, 12_345_678, 200_000_000].map(tracked),
            ["0", "38,290", "322.52k", "1,723.0k", "12.345M", "99.999M"]
        );
        assert_eq!([557, 12_345, 2_500_000].map(scored), ["557", "12K", "2M"]);
        assert_eq!(
            [999, 1_005, 1_050, 1_500, 2_000_000, 1_234_567_890].map(|value| compact(value, 2)),
            ["999", "1K", "1.05K", "1.50K", "2M", "1.23B"]
        );
        assert_eq!(
            [1_050, 1_250].map(|value| compact(value, 1)),
            ["1K", "1.2K"]
        );
    }
}
