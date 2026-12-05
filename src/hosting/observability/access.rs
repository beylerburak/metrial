//! nginx combined access-log parsing.
#[derive(Debug)]
pub struct Access {
    pub hour: chrono::DateTime<chrono::Utc>,
    pub ip: String,
    pub path: String,
    pub status: u16,
    pub bytes: u64,
    pub referrer: String,
    pub bot: bool,
}
/// nginx's built-in combined format and metrial's `metrial_noquery` variant (the URI without
/// query string), also accepted when optional UA/referrer are absent.
pub fn parse_access(line: &str) -> Option<Access> {
    let ip = line
        .split_whitespace()
        .next()?
        .parse::<std::net::IpAddr>()
        .ok()?
        .to_string();
    let (_, rest) = line.split_once('[')?;
    let (date, rest) = rest.split_once(']')?;
    let time = chrono::DateTime::parse_from_str(date, "%d/%b/%Y:%H:%M:%S %z")
        .ok()?
        .with_timezone(&chrono::Utc);
    let hour = chrono::DateTime::from_timestamp(time.timestamp().div_euclid(3600) * 3600, 0)?;
    let mut quoted = rest.split('"');
    quoted.next()?;
    let request = quoted.next()?;
    // `METHOD URI PROTOCOL`; the URI may hold spaces in the `metrial_noquery` format (`$uri` is
    // decoded), so it is everything between the method and the protocol.
    let (_, target) = request.split_once(' ')?;
    let path = target
        .rsplit_once(' ')
        .map_or(target, |(uri, _)| uri)
        .split('?')
        .next()?
        .chars()
        .take(256)
        .collect();
    let mut fields = quoted.next()?.split_whitespace();
    let status = fields.next()?.parse().ok()?;
    if !(100..=599).contains(&status) {
        return None;
    }
    let bytes = match fields.next()? {
        "-" => 0,
        s => s.parse().ok()?,
    };
    let referrer = quoted.next().unwrap_or("-").chars().take(256).collect();
    quoted.next();
    let ua = quoted.next().unwrap_or("").to_ascii_lowercase();
    let bot = ["bot", "crawl", "spider", "slurp", "headless"]
        .iter()
        .any(|s| ua.contains(s));
    Some(Access {
        hour,
        ip,
        path,
        status,
        bytes,
        referrer,
        bot,
    })
}
