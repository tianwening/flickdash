//! A tiny arithmetic evaluator used by the M1 calculator command.
//!
//! Only unambiguous arithmetic is accepted: numbers, `+ - * / % ^`, parentheses and
//! unary minus. Anything else returns `None` so the launcher can fall back to a
//! normal text search.

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(f64),
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Caret,
    Open,
    Close,
}

const MAX_INPUT_CHARS: usize = 200;
const MAX_DEPTH: usize = 32;

fn tokenize(input: &str) -> Option<Vec<Token>> {
    let mut tokens = Vec::new();
    let mut chars = input.chars().peekable();
    while let Some(character) = chars.next() {
        match character {
            ' ' | '\t' => continue,
            '+' => tokens.push(Token::Plus),
            '-' => tokens.push(Token::Minus),
            '*' => tokens.push(Token::Star),
            '/' => tokens.push(Token::Slash),
            '%' => tokens.push(Token::Percent),
            '^' => tokens.push(Token::Caret),
            '(' => tokens.push(Token::Open),
            ')' => tokens.push(Token::Close),
            '0'..='9' | '.' => {
                let mut number = String::new();
                number.push(character);
                while let Some(next) = chars.peek() {
                    if next.is_ascii_digit() || *next == '.' {
                        number.push(*next);
                        chars.next();
                    } else {
                        break;
                    }
                }
                let value: f64 = number.parse().ok()?;
                if !value.is_finite() {
                    return None;
                }
                tokens.push(Token::Number(value));
            }
            _ => return None,
        }
    }
    if tokens.is_empty() {
        return None;
    }
    Some(tokens)
}

struct Parser<'a> {
    tokens: &'a [Token],
    position: usize,
    depth: usize,
}

impl<'a> Parser<'a> {
    fn new(tokens: &'a [Token]) -> Self {
        Parser {
            tokens,
            position: 0,
            depth: 0,
        }
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.position)
    }

    fn expression(&mut self) -> Option<f64> {
        let mut value = self.term()?;
        loop {
            match self.peek() {
                Some(Token::Plus) => {
                    self.position += 1;
                    value += self.term()?;
                }
                Some(Token::Minus) => {
                    self.position += 1;
                    value -= self.term()?;
                }
                _ => return Some(value),
            }
        }
    }

    fn term(&mut self) -> Option<f64> {
        let mut value = self.unary()?;
        loop {
            match self.peek() {
                Some(Token::Star) => {
                    self.position += 1;
                    value *= self.unary()?;
                }
                Some(Token::Slash) => {
                    self.position += 1;
                    let divisor = self.unary()?;
                    if divisor == 0.0 {
                        return None;
                    }
                    value /= divisor;
                }
                Some(Token::Percent) => {
                    self.position += 1;
                    let divisor = self.unary()?;
                    if divisor == 0.0 {
                        return None;
                    }
                    value %= divisor;
                }
                _ => return Some(value),
            }
        }
    }

    fn unary(&mut self) -> Option<f64> {
        match self.peek() {
            Some(Token::Minus) => {
                self.position += 1;
                Some(-self.unary()?)
            }
            Some(Token::Plus) => {
                self.position += 1;
                self.unary()
            }
            _ => self.power(),
        }
    }

    /// Exponentiation binds tighter than a leading sign and is
    /// right-associative: `-2^2` is `-4` and `2^3^2` is `512`.
    fn power(&mut self) -> Option<f64> {
        let base = self.primary()?;
        if matches!(self.peek(), Some(Token::Caret)) {
            self.position += 1;
            let exponent = self.unary()?;
            let value = base.powf(exponent);
            if !value.is_finite() {
                return None;
            }
            return Some(value);
        }
        Some(base)
    }

    fn primary(&mut self) -> Option<f64> {
        match self.peek().cloned() {
            Some(Token::Number(value)) => {
                self.position += 1;
                Some(value)
            }
            Some(Token::Open) => {
                if self.depth >= MAX_DEPTH {
                    return None;
                }
                self.position += 1;
                self.depth += 1;
                let value = self.expression()?;
                self.depth -= 1;
                match self.peek() {
                    Some(Token::Close) => {
                        self.position += 1;
                        Some(value)
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }
}

/// Evaluates an arithmetic expression, returning `None` when the input is not a
/// complete, finite arithmetic expression.
pub fn evaluate(expression: &str) -> Option<f64> {
    let trimmed = expression.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_INPUT_CHARS {
        return None;
    }
    let tokens = tokenize(trimmed)?;
    let mut parser = Parser::new(&tokens);
    let value = parser.expression()?;
    if parser.position != tokens.len() {
        return None;
    }
    if !value.is_finite() {
        return None;
    }
    Some(value)
}

/// Reports whether the input looks like an arithmetic expression a person
/// intended to calculate. A bare number is not enough: typing `2024` should
/// search for apps, not offer `= 2024`.
pub fn looks_like_expression(input: &str) -> bool {
    let trimmed = input.trim();
    trimmed.len() > 1
        && trimmed
            .chars()
            .any(|value| matches!(value, '+' | '-' | '*' | '/' | '%' | '^'))
}

/// Formats a result for display: integers lose the fractional part and other
/// values are trimmed to at most ten decimal places.
pub fn format_result(value: f64) -> String {
    if value == 0.0 {
        return "0".to_string();
    }
    if value.abs() >= 1e15 {
        // `as i64` would saturate for large values, which used to print the
        // same number for every huge result.
        let text = format!("{value:.10e}");
        let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
        let mantissa = mantissa.trim_end_matches('0').trim_end_matches('.');
        return format!("{mantissa}e{exponent}");
    }
    if value.fract().abs() < f64::EPSILON {
        return format!("{}", value as i64);
    }
    let mut text = format!("{value:.10}");
    while text.ends_with('0') {
        text.pop();
    }
    if text.ends_with('.') {
        text.pop();
    }
    text
}

/// Convenience helper returning the formatted result of an expression.
pub fn evaluate_text(expression: &str) -> Option<String> {
    evaluate(expression).map(format_result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(expression: &str) -> f64 {
        evaluate(expression).unwrap_or_else(|| panic!("expected {expression} to evaluate"))
    }

    #[test]
    fn evaluates_basic_arithmetic() {
        assert_eq!(value("1+2"), 3.0);
        assert_eq!(value("2*3"), 6.0);
        assert_eq!(value("10/4"), 2.5);
        assert_eq!(value("7-9"), -2.0);
    }

    #[test]
    fn respects_precedence_parentheses_and_unary_minus() {
        assert_eq!(value("1+2*3"), 7.0);
        assert_eq!(value("(1+2)*3"), 9.0);
        assert_eq!(value("-3+1"), -2.0);
        assert_eq!(value("2^10"), 1024.0);
        assert_eq!(value("-(2+3)*2"), -10.0);
    }

    #[test]
    fn percent_is_modulo() {
        assert_eq!(value("10%3"), 1.0);
        assert!(evaluate("5%0").is_none());
    }

    #[test]
    fn exponentiation_is_right_associative_and_binds_tighter_than_sign() {
        assert_eq!(value("2^3^2"), 512.0);
        assert_eq!(value("-2^2"), -4.0);
        assert_eq!(value("2^-2"), 0.25);
        assert_eq!(value("(1+1)^3"), 8.0);
    }

    #[test]
    fn rejects_non_arithmetic_input() {
        assert!(evaluate("abc").is_none());
        assert!(evaluate("1+").is_none());
        assert!(evaluate("(1+2").is_none());
        assert!(evaluate("1 2").is_none());
        assert!(evaluate("").is_none());
        assert!(evaluate("1/0").is_none());
        assert!(evaluate("5%0").is_none());
    }

    #[test]
    fn formats_results_without_noise() {
        assert_eq!(format_result(3.0), "3");
        assert_eq!(format_result(-0.0), "0");
        assert_eq!(format_result(2.5), "2.5");
        assert_eq!(format_result(1.0 / 3.0), "0.3333333333");
        assert_eq!(evaluate_text("12*12").as_deref(), Some("144"));
    }

    #[test]
    fn huge_results_do_not_saturate() {
        let text = evaluate_text("10^20").expect("value");
        assert_eq!(text, "1e20");
        let text = evaluate_text("10^30").expect("value");
        assert!(text.contains("e30"), "unexpected {text}");
        assert!(evaluate("10^400").is_none());
    }

    #[test]
    fn deep_nesting_and_long_input_are_rejected() {
        let deep = format!("{}1{}", "(".repeat(40), ")".repeat(40));
        assert!(evaluate(&deep).is_none());
        let long = format!("1{}", "+1".repeat(200));
        assert!(evaluate(&long).is_none());
        // A reasonable nesting depth still works.
        let ok = format!("{}1{}", "(".repeat(8), ")".repeat(8));
        assert_eq!(evaluate(&ok), Some(1.0));
    }

    #[test]
    fn only_operator_expressions_look_like_calculations() {
        assert!(looks_like_expression("1+2"));
        assert!(looks_like_expression(" 10 / 4 "));
        assert!(looks_like_expression("2^8"));
        assert!(looks_like_expression("(1+2)*3"));

        assert!(!looks_like_expression("2024"));
        assert!(!looks_like_expression("1"));
        assert!(!looks_like_expression(""));
        assert!(!looks_like_expression("   "));
    }
}
