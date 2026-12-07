//! The flag reading the commands share: `--flag value` or `--flag=value`, switches, and flags given more than once.

/// A command line read against the flags a command takes.
#[derive(Debug, Default)]
pub(crate) struct Parsed {
    /// Every word that is not a flag or a flag's value, in order.
    pub(crate) positional: Vec<String>,
    /// Every flag that took a value, under its first spelling, with its value, in the order given.
    pub(crate) values: Vec<(String, String)>,
    pairs: Vec<(String, [String; 2])>,
    switches: Vec<String>,
}

impl Parsed {
    /// The value `flag` was last given.
    pub(crate) fn value(&self, flag: &str) -> Option<&str> {
        (self.values.iter().rev())
            .find(|(name, _)| name == flag)
            .map(|(_, value)| value.as_str())
    }

    /// Every value `flag` was given, in order.
    pub(crate) fn values<'a>(&'a self, flag: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        (self.values.iter())
            .filter(move |(name, _)| name == flag)
            .map(|(_, value)| value.as_str())
    }

    /// The two words each time `flag` was given, in order.
    pub(crate) fn pairs<'a>(
        &'a self,
        flag: &'a str,
    ) -> impl Iterator<Item = (&'a str, &'a str)> + 'a {
        (self.pairs.iter())
            .filter(move |(name, _)| name == flag)
            .map(|(_, [first, second])| (first.as_str(), second.as_str()))
    }

    /// Whether the switch `name` was given, by its first spelling.
    pub(crate) fn has(&self, name: &str) -> bool {
        self.switches.iter().any(|s| s == name)
    }
}

/// The first spelling of the entry of `specs` that `word` spells; an entry lists its spellings split by `|`, as `--format|-f`.
fn spelled<'a>(specs: &[&'a str], word: &str) -> Option<&'a str> {
    (specs.iter())
        .find(|spec| spec.split('|').any(|spelling| spelling == word))
        .and_then(|spec| spec.split('|').next())
}

/// Read `args`: a flag in `takes` takes the next word or what follows its `=`, one in `switches` takes nothing, and any other word that starts with `--` is refused.
pub(crate) fn parse(args: &[String], takes: &[&str], switches: &[&str]) -> Result<Parsed, String> {
    parse_with_pairs(args, takes, &[], switches)
}

/// Read `args` as [`parse`] does, where a flag in `pairs` takes the next two words.
pub(crate) fn parse_with_pairs(
    args: &[String],
    takes: &[&str],
    pairs: &[&str],
    switches: &[&str],
) -> Result<Parsed, String> {
    read(args, takes, pairs, switches, None)
}

/// Read `args` as [`parse`] does, and pass every other word, flag or not, through in order, for a reader of another grammar.
pub(crate) fn parse_known(
    args: &[String],
    takes: &[&str],
    switches: &[&str],
) -> Result<(Parsed, Vec<String>), String> {
    let mut passed = Vec::new();
    let parsed = read(args, takes, &[], switches, Some(&mut passed))?;
    Ok((parsed, passed))
}

/// Read `args`; a word no flag takes goes to `passed` where there is one, and is otherwise a positional or, starting with `--`, refused.
fn read(
    args: &[String],
    takes: &[&str],
    pairs: &[&str],
    switches: &[&str],
    mut passed: Option<&mut Vec<String>>,
) -> Result<Parsed, String> {
    let mut parsed = Parsed::default();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if let Some(switch) = spelled(switches, arg) {
            parsed.switches.push(switch.to_string());
            continue;
        }
        if let Some(flag) = spelled(pairs, arg) {
            let (Some(first), Some(second)) = (args.next(), args.next()) else {
                return Err(format!("{arg} needs two values"));
            };
            (parsed.pairs).push((flag.to_string(), [first.clone(), second.clone()]));
            continue;
        }
        let (word, inline) = match arg.split_once('=') {
            Some((word, value)) => (word, Some(value)),
            None => (arg.as_str(), None),
        };
        if let Some(flag) = spelled(takes, word) {
            let value = match inline {
                Some(value) => value.to_string(),
                None => (args.next().cloned()).ok_or_else(|| format!("{word} needs a value"))?,
            };
            parsed.values.push((flag.to_string(), value));
        } else if let Some(passed) = passed.as_deref_mut() {
            passed.push(arg.clone());
        } else if arg.starts_with("--") {
            return Err(format!("unknown option {arg}"));
        } else {
            parsed.positional.push(arg.clone());
        }
    }
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::{parse, parse_known, parse_with_pairs};

    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(String::from).collect()
    }

    const TAKES: &[&str] = &["--game", "--tag|-t"];
    const SWITCHES: &[&str] = &["--json|-j"];

    #[test]
    fn a_flag_reads_alike_with_a_space_or_an_equals_sign() {
        let spaced =
            parse(&words("a --game x -t 1 b --tag 2 -j"), TAKES, SWITCHES).expect("it parses");
        let joined =
            parse(&words("a --game=x -t=1 b --tag=2 --json"), TAKES, SWITCHES).expect("it parses");
        for parsed in [&spaced, &joined] {
            assert_eq!(parsed.positional, ["a", "b"]);
            assert_eq!(parsed.value("--game"), Some("x"));
            assert_eq!(parsed.values("--tag").collect::<Vec<_>>(), ["1", "2"]);
            assert_eq!(parsed.value("--tag"), Some("2"));
            assert!(parsed.has("--json"));
        }
        assert_eq!(spaced.values, joined.values);
    }

    #[test]
    fn an_unknown_flag_and_a_missing_value_are_refused() {
        let refused = |line: &str| parse(&words(line), TAKES, SWITCHES).unwrap_err();
        assert_eq!(refused("--game x --bogus"), "unknown option --bogus");
        assert_eq!(refused("--bogus=1"), "unknown option --bogus=1");
        assert_eq!(refused("--json=1"), "unknown option --json=1");
        assert_eq!(refused("a --game"), "--game needs a value");
        assert_eq!(refused("-t"), "-t needs a value");
    }

    #[test]
    fn a_flag_of_two_values_takes_the_next_two_words() {
        let parsed = parse_with_pairs(
            &words("a --on x 1 b --game g --on y 2"),
            TAKES,
            &["--on"],
            SWITCHES,
        )
        .expect("it parses");
        assert_eq!(parsed.positional, ["a", "b"]);
        assert_eq!(
            parsed.pairs("--on").collect::<Vec<_>>(),
            [("x", "1"), ("y", "2")]
        );
        assert_eq!(parsed.value("--game"), Some("g"));
        let refused = parse_with_pairs(&words("a --on x"), TAKES, &["--on"], SWITCHES);
        assert_eq!(refused.unwrap_err(), "--on needs two values");
    }

    #[test]
    fn the_words_another_reader_takes_pass_through_in_order() {
        let (parsed, passed) = parse_known(
            &words("a --game x -f DXT1 --srgb b --tag=2 -Name- -j --other=3"),
            TAKES,
            SWITCHES,
        )
        .expect("it parses");
        assert_eq!(parsed.value("--game"), Some("x"));
        assert_eq!(parsed.value("--tag"), Some("2"));
        assert!(parsed.has("--json"));
        assert!(parsed.positional.is_empty());
        assert_eq!(
            passed,
            ["a", "-f", "DXT1", "--srgb", "b", "-Name-", "--other=3"]
        );
        let refused = parse_known(&words("a --game"), TAKES, SWITCHES);
        assert_eq!(refused.unwrap_err(), "--game needs a value");
    }
}
