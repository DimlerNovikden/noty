//! Safe formula engine for database formula/rollup properties.
//! Own lexer + Pratt parser + interpreter; no eval, no I/O, no arbitrary code.

use crate::error::{NotyError, Result};
use chrono::{Datelike, Duration, Local, Months, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Value {
    Null,
    Bool(bool),
    Number(f64),
    Text(String),
}

impl Value {
    pub fn from_json(v: &serde_json::Value) -> Value {
        match v {
            serde_json::Value::Null => Value::Null,
            serde_json::Value::Bool(b) => Value::Bool(*b),
            serde_json::Value::Number(n) => Value::Number(n.as_f64().unwrap_or(0.0)),
            serde_json::Value::String(s) => Value::Text(s.clone()),
            other => Value::Text(other.to_string()),
        }
    }

    pub fn to_json(&self) -> serde_json::Value {
        match self {
            Value::Null => serde_json::Value::Null,
            Value::Bool(b) => serde_json::Value::Bool(*b),
            Value::Number(n) => serde_json::Number::from_f64(*n)
                .map(serde_json::Value::Number)
                .unwrap_or(serde_json::Value::Null),
            Value::Text(s) => serde_json::Value::String(s.clone()),
        }
    }

    pub fn as_text(&self) -> String {
        match self {
            Value::Null => String::new(),
            Value::Bool(b) => b.to_string(),
            Value::Number(n) => {
                if n.fract() == 0.0 && n.abs() < 1e15 {
                    format!("{}", *n as i64)
                } else {
                    format!("{n}")
                }
            }
            Value::Text(s) => s.clone(),
        }
    }

    pub fn as_number(&self) -> Option<f64> {
        match self {
            Value::Number(n) => Some(*n),
            Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
            Value::Text(s) => s.trim().replace(',', ".").parse::<f64>().ok(),
            Value::Null => None,
        }
    }

    pub fn truthy(&self) -> bool {
        match self {
            Value::Null => false,
            Value::Bool(b) => *b,
            Value::Number(n) => *n != 0.0 && !n.is_nan(),
            Value::Text(s) => !s.is_empty(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Num(f64),
    Str(String),
    Ident(String),
    Op(String),
    LParen,
    RParen,
    Comma,
}

fn lex(src: &str) -> Result<Vec<Token>> {
    let chars: Vec<char> = src.chars().collect();
    let mut i = 0;
    let mut out = Vec::new();
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c.is_ascii_digit() || (c == '.' && i + 1 < chars.len() && chars[i + 1].is_ascii_digit())
        {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            let s: String = chars[start..i].iter().collect();
            let n: f64 = s
                .parse()
                .map_err(|_| NotyError::Formula(format!("некорректное число: {s}")))?;
            out.push(Token::Num(n));
            continue;
        }
        if c == '"' || c == '\'' {
            let quote = c;
            i += 1;
            let mut s = String::new();
            let mut closed = false;
            while i < chars.len() {
                let ch = chars[i];
                if ch == '\\' && i + 1 < chars.len() {
                    let next = chars[i + 1];
                    s.push(match next {
                        'n' => '\n',
                        't' => '\t',
                        other => other,
                    });
                    i += 2;
                    continue;
                }
                if ch == quote {
                    closed = true;
                    i += 1;
                    break;
                }
                s.push(ch);
                i += 1;
            }
            if !closed {
                return Err(NotyError::Formula("незакрытая строка".into()));
            }
            out.push(Token::Str(s));
            continue;
        }
        if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let s: String = chars[start..i].iter().collect();
            out.push(Token::Ident(s));
            continue;
        }
        if c == '(' {
            out.push(Token::LParen);
            i += 1;
            continue;
        }
        if c == ')' {
            out.push(Token::RParen);
            i += 1;
            continue;
        }
        if c == ',' {
            out.push(Token::Comma);
            i += 1;
            continue;
        }
        // operators
        let two: String = chars[i..(i + 2).min(chars.len())].iter().collect();
        if ["==", "!=", "<>", "<=", ">=", "&&", "||"].contains(&two.as_str()) {
            out.push(Token::Op(if two == "<>" { "!=".into() } else { two }));
            i += 2;
            continue;
        }
        if "+-*/%<>!=".contains(c) {
            out.push(Token::Op(c.to_string()));
            i += 1;
            continue;
        }
        return Err(NotyError::Formula(format!("неожиданный символ: {c}")));
    }
    Ok(out)
}

#[derive(Debug, Clone)]
enum Expr {
    Lit(Value),
    Var(String),
    Unary(String, Box<Expr>),
    Binary(String, Box<Expr>, Box<Expr>),
    Call(String, Vec<Expr>),
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<Token> {
        let t = self.tokens.get(self.pos).cloned();
        if t.is_some() {
            self.pos += 1;
        }
        t
    }

    fn parse_expr(&mut self, min_prec: u8) -> Result<Expr> {
        let mut lhs = self.parse_prefix()?;
        while let Some(Token::Op(op)) = self.peek().cloned() {
            let prec = precedence(&op);
            if prec < min_prec {
                break;
            }
            self.next();
            let rhs = self.parse_expr(prec + 1)?;
            lhs = Expr::Binary(op, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_prefix(&mut self) -> Result<Expr> {
        let tok = self
            .next()
            .ok_or_else(|| NotyError::Formula("неожиданный конец формулы".into()))?;
        match tok {
            Token::Num(n) => Ok(Expr::Lit(Value::Number(n))),
            Token::Str(s) => Ok(Expr::Lit(Value::Text(s))),
            Token::LParen => {
                let e = self.parse_expr(0)?;
                match self.next() {
                    Some(Token::RParen) => Ok(e),
                    _ => Err(NotyError::Formula("ожидалась ')'".into())),
                }
            }
            Token::Op(op) if op == "-" || op == "+" || op == "!" => {
                let operand = self.parse_expr(7)?;
                Ok(Expr::Unary(op, Box::new(operand)))
            }
            Token::Ident(name) => {
                let lower = name.to_lowercase();
                if self.peek() == Some(&Token::LParen) {
                    self.next();
                    let mut args = Vec::new();
                    if self.peek() == Some(&Token::RParen) {
                        self.next();
                    } else {
                        loop {
                            args.push(self.parse_expr(0)?);
                            match self.next() {
                                Some(Token::Comma) => continue,
                                Some(Token::RParen) => break,
                                _ => {
                                    return Err(NotyError::Formula(format!(
                                        "ошибка в аргументах {name}"
                                    )))
                                }
                            }
                        }
                    }
                    Ok(Expr::Call(lower, args))
                } else {
                    match lower.as_str() {
                        "true" => Ok(Expr::Lit(Value::Bool(true))),
                        "false" => Ok(Expr::Lit(Value::Bool(false))),
                        "null" => Ok(Expr::Lit(Value::Null)),
                        _ => Ok(Expr::Var(name)),
                    }
                }
            }
            other => Err(NotyError::Formula(format!("неожиданный токен: {other:?}"))),
        }
    }
}

fn precedence(op: &str) -> u8 {
    match op {
        "||" => 1,
        "&&" => 2,
        "==" | "!=" => 3,
        "<" | "<=" | ">" | ">=" => 4,
        "+" | "-" => 5,
        "*" | "/" | "%" => 6,
        _ => 0,
    }
}

fn compile(src: &str) -> Result<Expr> {
    let tokens = lex(src)?;
    if tokens.is_empty() {
        return Err(NotyError::Formula("пустая формула".into()));
    }
    let mut p = Parser { tokens, pos: 0 };
    let expr = p.parse_expr(0)?;
    if p.pos != p.tokens.len() {
        return Err(NotyError::Formula("лишние символы в конце формулы".into()));
    }
    Ok(expr)
}

fn parse_date(s: &str) -> Option<NaiveDate> {
    let t = s.trim();
    NaiveDate::parse_from_str(t, "%Y-%m-%d")
        .ok()
        .or_else(|| NaiveDate::parse_from_str(t, "%d.%m.%Y").ok())
}

fn date_add(date: &str, n: f64, unit: &str) -> Result<Value> {
    let d =
        parse_date(date).ok_or_else(|| NotyError::Formula(format!("некорректная дата: {date}")))?;
    let amount = n as i64;
    let out = match unit.to_lowercase().as_str() {
        "day" | "days" | "д" | "дней" | "день" => d + Duration::days(amount),
        "week" | "weeks" | "нед" => d + Duration::days(amount * 7),
        "month" | "months" | "мес" => {
            if amount >= 0 {
                d.checked_add_months(Months::new(amount as u32))
                    .ok_or_else(|| NotyError::Formula("переполнение даты".into()))?
            } else {
                d.checked_sub_months(Months::new((-amount) as u32))
                    .ok_or_else(|| NotyError::Formula("переполнение даты".into()))?
            }
        }
        "year" | "years" | "год" => {
            if amount >= 0 {
                d.checked_add_months(Months::new((amount * 12) as u32))
                    .ok_or_else(|| NotyError::Formula("переполнение даты".into()))?
            } else {
                d.checked_sub_months(Months::new(((-amount) * 12) as u32))
                    .ok_or_else(|| NotyError::Formula("переполнение даты".into()))?
            }
        }
        _ => {
            return Err(NotyError::Formula(format!(
                "неизвестная единица даты: {unit}"
            )))
        }
    };
    Ok(Value::Text(out.format("%Y-%m-%d").to_string()))
}

fn format_date(date: &str, fmt: &str) -> Result<Value> {
    let d =
        parse_date(date).ok_or_else(|| NotyError::Formula(format!("некорректная дата: {date}")))?;
    let chrono_fmt = if fmt.contains('%') {
        fmt.to_string()
    } else {
        fmt.replace("YYYY", "%Y")
            .replace("MM", "%m")
            .replace("DD", "%d")
    };
    Ok(Value::Text(d.format(&chrono_fmt).to_string()))
}

fn eval(expr: &Expr, props: &HashMap<String, Value>) -> Result<Value> {
    match expr {
        Expr::Lit(v) => Ok(v.clone()),
        Expr::Var(name) => Ok(props
            .get(name)
            .cloned()
            .or_else(|| {
                props
                    .iter()
                    .find(|(k, _)| k.to_lowercase() == name.to_lowercase())
                    .map(|(_, v)| v.clone())
            })
            .unwrap_or(Value::Null)),
        Expr::Unary(op, inner) => {
            let v = eval(inner, props)?;
            match op.as_str() {
                "!" => Ok(Value::Bool(!v.truthy())),
                "-" => match v.as_number() {
                    Some(n) => Ok(Value::Number(-n)),
                    None => Err(NotyError::Formula("унарный минус требует число".into())),
                },
                "+" => match v.as_number() {
                    Some(n) => Ok(Value::Number(n)),
                    None => Err(NotyError::Formula("унарный плюс требует число".into())),
                },
                _ => Err(NotyError::Formula(format!("неизвестный оператор {op}"))),
            }
        }
        Expr::Binary(op, l, r) => {
            // short-circuit boolean operators
            if op == "&&" {
                let lv = eval(l, props)?;
                return if !lv.truthy() {
                    Ok(Value::Bool(false))
                } else {
                    Ok(Value::Bool(eval(r, props)?.truthy()))
                };
            }
            if op == "||" {
                let lv = eval(l, props)?;
                return if lv.truthy() {
                    Ok(Value::Bool(true))
                } else {
                    Ok(Value::Bool(eval(r, props)?.truthy()))
                };
            }
            let lv = eval(l, props)?;
            let rv = eval(r, props)?;
            match op.as_str() {
                "+" => match (&lv, &rv) {
                    (Value::Number(a), Value::Number(b)) => Ok(Value::Number(a + b)),
                    _ => Ok(Value::Text(format!("{}{}", lv.as_text(), rv.as_text()))),
                },
                "-" | "*" | "/" | "%" => {
                    let a = lv.as_number().ok_or_else(|| {
                        NotyError::Formula(format!("оператор {op}: слева не число"))
                    })?;
                    let b = rv.as_number().ok_or_else(|| {
                        NotyError::Formula(format!("оператор {op}: справа не число"))
                    })?;
                    if (op == "/" || op == "%") && b == 0.0 {
                        return Err(NotyError::Formula("деление на ноль".into()));
                    }
                    Ok(Value::Number(match op.as_str() {
                        "-" => a - b,
                        "*" => a * b,
                        "/" => a / b,
                        _ => a % b,
                    }))
                }
                "==" | "!=" => {
                    let eq = match (&lv, &rv) {
                        (Value::Null, Value::Null) => true,
                        (Value::Null, _) | (_, Value::Null) => false,
                        (Value::Bool(a), Value::Bool(b)) => a == b,
                        (Value::Number(a), Value::Number(b)) => a == b,
                        (Value::Text(a), Value::Text(b)) => a == b,
                        _ => lv.as_text() == rv.as_text(),
                    };
                    Ok(Value::Bool(if op == "==" { eq } else { !eq }))
                }
                "<" | "<=" | ">" | ">=" => {
                    let ord = match (&lv, &rv) {
                        (Value::Number(a), Value::Number(b)) => a.partial_cmp(b),
                        _ => Some(lv.as_text().cmp(&rv.as_text())),
                    };
                    let Some(ord) = ord else {
                        return Ok(Value::Bool(false));
                    };
                    use std::cmp::Ordering::*;
                    Ok(Value::Bool(match op.as_str() {
                        "<" => ord == Less,
                        "<=" => ord != Greater,
                        ">" => ord == Greater,
                        _ => ord != Less,
                    }))
                }
                _ => Err(NotyError::Formula(format!("неизвестный оператор {op}"))),
            }
        }
        Expr::Call(name, args) => {
            if name == "if" {
                if args.len() != 3 {
                    return Err(NotyError::Formula("if ожидает 3 аргумента".into()));
                }
                let cond = eval(&args[0], props)?.truthy();
                return eval(if cond { &args[1] } else { &args[2] }, props);
            }
            let vals: Vec<Value> = args
                .iter()
                .map(|a| eval(a, props))
                .collect::<Result<Vec<_>>>()?;
            let arg = |i: usize| vals.get(i).cloned().unwrap_or(Value::Null);
            let num = |i: usize| {
                arg(i).as_number().ok_or_else(|| {
                    NotyError::Formula(format!("{name}: аргумент {} должен быть числом", i + 1))
                })
            };
            match name.as_str() {
                "prop" => {
                    let key = arg(0).as_text();
                    Ok(props
                        .get(&key)
                        .cloned()
                        .or_else(|| {
                            props
                                .iter()
                                .find(|(k, _)| k.to_lowercase() == key.to_lowercase())
                                .map(|(_, v)| v.clone())
                        })
                        .unwrap_or(Value::Null))
                }
                "concat" => Ok(Value::Text(
                    vals.iter()
                        .map(|v| v.as_text())
                        .collect::<Vec<_>>()
                        .join(""),
                )),
                "length" => match arg(0) {
                    Value::Text(s) => Ok(Value::Number(s.chars().count() as f64)),
                    other => Ok(Value::Number(other.as_text().chars().count() as f64)),
                },
                "lower" => Ok(Value::Text(arg(0).as_text().to_lowercase())),
                "upper" => Ok(Value::Text(arg(0).as_text().to_uppercase())),
                "trim" => Ok(Value::Text(arg(0).as_text().trim().to_string())),
                "contains" => Ok(Value::Bool(
                    arg(0)
                        .as_text()
                        .to_lowercase()
                        .contains(&arg(1).as_text().to_lowercase()),
                )),
                "text" => Ok(Value::Text(arg(0).as_text())),
                "number" => Ok(match arg(0).as_number() {
                    Some(n) => Value::Number(n),
                    None => Value::Null,
                }),
                "abs" => Ok(Value::Number(num(0)?.abs())),
                "round" => {
                    let decimals = if vals.len() > 1 { num(1)? as i32 } else { 0 };
                    let factor = 10f64.powi(decimals);
                    Ok(Value::Number((num(0)? * factor).round() / factor))
                }
                "floor" => Ok(Value::Number(num(0)?.floor())),
                "ceil" => Ok(Value::Number(num(0)?.ceil())),
                "min" => {
                    let mut m = num(0)?;
                    for i in 1..vals.len() {
                        m = m.min(num(i)?);
                    }
                    Ok(Value::Number(m))
                }
                "max" => {
                    let mut m = num(0)?;
                    for i in 1..vals.len() {
                        m = m.max(num(i)?);
                    }
                    Ok(Value::Number(m))
                }
                "dateadd" => {
                    if vals.len() != 3 {
                        return Err(NotyError::Formula("dateAdd ожидает 3 аргумента".into()));
                    }
                    date_add(&arg(0).as_text(), num(1)?, &arg(2).as_text())
                }
                "formatdate" => {
                    if vals.len() != 2 {
                        return Err(NotyError::Formula("formatDate ожидает 2 аргумента".into()));
                    }
                    format_date(&arg(0).as_text(), &arg(1).as_text())
                }
                "today" | "now" => Ok(Value::Text(Local::now().format("%Y-%m-%d").to_string())),
                "year" => parse_date(&arg(0).as_text())
                    .map(|d| Value::Number(d.year() as f64))
                    .ok_or_else(|| NotyError::Formula("некорректная дата".into())),
                _ => Err(NotyError::Formula(format!("неизвестная функция: {name}"))),
            }
        }
    }
}

pub fn evaluate(expr: &str, props: &HashMap<String, Value>) -> Result<Value> {
    let ast = compile(expr)?;
    eval(&ast, props)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> HashMap<String, Value> {
        let mut m = HashMap::new();
        m.insert("Статус".into(), Value::Text("Готово".into()));
        m.insert("Баллы".into(), Value::Number(4.0));
        m.insert("Срок".into(), Value::Text("2026-12-23".into()));
        m.insert("Флаг".into(), Value::Bool(true));
        m
    }

    fn num(v: Value) -> f64 {
        v.as_number().unwrap()
    }

    #[test]
    fn arithmetic_and_precedence() {
        let c = ctx();
        assert_eq!(num(evaluate("1 + 2 * 3", &c).unwrap()), 7.0);
        assert_eq!(num(evaluate("(1 + 2) * 3", &c).unwrap()), 9.0);
        assert_eq!(num(evaluate("10 / 4", &c).unwrap()), 2.5);
        assert_eq!(num(evaluate("7 % 4", &c).unwrap()), 3.0);
        assert_eq!(num(evaluate("-prop(\"Баллы\") + 10", &c).unwrap()), 6.0);
    }

    #[test]
    fn prop_and_case_insensitive_lookup() {
        let c = ctx();
        assert_eq!(
            evaluate("prop(\"Статус\")", &c).unwrap(),
            Value::Text("Готово".into())
        );
        assert_eq!(evaluate("prop(\"баллы\")", &c).unwrap(), Value::Number(4.0));
        assert_eq!(evaluate("prop(\"Нет такого\")", &c).unwrap(), Value::Null);
    }

    #[test]
    fn conditionals_and_short_circuit() {
        let c = ctx();
        assert_eq!(
            evaluate("if(prop(\"Баллы\") > 3, \"много\", \"мало\")", &c).unwrap(),
            Value::Text("много".into())
        );
        assert_eq!(
            evaluate("if(false, 1/0, 5)", &c).unwrap(),
            Value::Number(5.0)
        );
        assert_eq!(evaluate("false && 1/0", &c).unwrap(), Value::Bool(false));
        assert_eq!(evaluate("true || 1/0", &c).unwrap(), Value::Bool(true));
    }

    #[test]
    fn strings_and_helpers() {
        let c = ctx();
        assert_eq!(
            evaluate("concat(\"Задача: \", prop(\"Статус\"))", &c).unwrap(),
            Value::Text("Задача: Готово".into())
        );
        assert_eq!(
            evaluate("upper(prop(\"Статус\"))", &c).unwrap(),
            Value::Text("ГОТОВО".into())
        );
        assert_eq!(evaluate("length(\"abc\")", &c).unwrap(), Value::Number(3.0));
        assert_eq!(
            evaluate("contains(lower(prop(\"Статус\")), \"готов\")", &c).unwrap(),
            Value::Bool(true)
        );
        assert_eq!(evaluate("\"a\" + 1", &c).unwrap(), Value::Text("a1".into()));
    }

    #[test]
    fn dates() {
        let c = ctx();
        assert_eq!(
            evaluate("dateAdd(prop(\"Срок\"), 5, \"days\")", &c).unwrap(),
            Value::Text("2026-12-28".into())
        );
        assert_eq!(
            evaluate("dateAdd(\"2026-01-31\", 1, \"months\")", &c).unwrap(),
            Value::Text("2026-02-28".into())
        );
        assert_eq!(
            evaluate("formatDate(prop(\"Срок\"), \"DD.MM.YYYY\")", &c).unwrap(),
            Value::Text("23.12.2026".into())
        );
        assert_eq!(num(evaluate("year(prop(\"Срок\"))", &c).unwrap()), 2026.0);
    }

    #[test]
    fn errors_are_reported() {
        let c = ctx();
        assert!(evaluate("1 / 0", &c).is_err());
        assert!(evaluate("неизвестная(\"x\")", &c).is_err());
        assert!(evaluate("1 +", &c).is_err());
        assert!(evaluate("\"незакрыто", &c).is_err());
        assert!(evaluate("", &c).is_err());
        assert!(evaluate("1 2", &c).is_err());
    }

    #[test]
    fn value_text_formatting() {
        assert_eq!(Value::Number(3.0).as_text(), "3");
        assert_eq!(Value::Number(3.5).as_text(), "3.5");
        assert_eq!(Value::Text("x".into()).as_text(), "x");
        assert_eq!(Value::Bool(true).as_text(), "true");
        assert_eq!(Value::Null.as_text(), "");
        assert_eq!(
            Value::from_json(&serde_json::json!(2)).as_number(),
            Some(2.0)
        );
    }
}
