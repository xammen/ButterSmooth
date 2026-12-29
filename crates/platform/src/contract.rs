// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What one copy of the program says to another on its command line. After an update the file has another version than the copy that
//! runs, and that one still starts it: to keep the taskbar (`--guard`, `--watch`), to place a strip (`--strip`), to take its place
//! (`--take-over`, `--again`) and to watch over that (`--handover`). So each of these says which wording it uses.
//!
//! Whoever changes the arguments of one of them counts `NOW` up and goes on reading the earlier wordings, all of them. What stays for
//! ever: the first argument of `--guard`, `--watch` and `--handover` is the number of a process, and whatever is not known is left
//! aside, so that an older copy that is asked by a newer one, after an update that went wrong, still does what matters.

/// The wording of today. Every version until 0.1.0 said none, and spoke the first one.
pub const NOW: u32 = 1;
/// All in one word, and not a number: the versions that do not know it leave it aside.
const SPEAKS: &str = "--speaks=";

/// To be added to such a command.
pub fn speaks() -> String {
    format!("{SPEAKS}{NOW}")
}
/// The arguments without that, and which wording they are in.
pub fn read(args: impl IntoIterator<Item = String>) -> (Vec<String>, u32) {
    let mut wording = 1;
    let mut rest = vec![];
    for a in args {
        match a.strip_prefix(SPEAKS) {
            Some(n) => wording = n.parse().unwrap_or(u32::MAX),
            None => rest.push(a),
        }
    }
    (rest, wording)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn words(t: &str) -> Vec<String> {
        t.split(' ').map(String::from).collect()
    }
    #[test]
    fn every_version_is_understood() {
        assert_eq!(read(words("--guard 1234")), (words("--guard 1234"), 1), "one from before 0.1.0");
        assert_eq!(read(words(&format!("--guard 1234 {}", speaks()))), (words("--guard 1234"), NOW));
        assert_eq!(read(words("--guard 1234 --speaks=7 more")), (words("--guard 1234 more"), 7));
        assert_eq!(read(words("--guard 1234 --speaks=x")).1, u32::MAX);
    }
    /// How a version from before 0.1.0 reads the strips it is to place: every number there is.
    #[test]
    fn an_earlier_version_does_not_take_it_for_a_number() {
        assert!(speaks().parse::<i64>().is_err());
        let numbers = words(&format!("5 3 0 1398 2560 1440 0 {}", speaks())).iter().filter_map(|a| a.parse::<i64>().ok()).count();
        assert_eq!(numbers, 7);
    }
}
