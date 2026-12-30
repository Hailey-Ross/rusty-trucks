//! The Lua library subset the retail chunks call (b1114 section 0), ported from Lua 5.1's lstrlib.c, ltablib.c,
//! lmathlib.c and lbaselib.c, plus the runner's `ChangeState`.
use super::interp::{compare, Interp};
use super::value::{Heap, TableId, Value};
use super::{rt, VmError};

pub const NAMES: [&str; 16] = [
    "string.format",
    "string.sub",
    "string.len",
    "table.getn",
    "table.sort",
    "table.insert",
    "table.remove",
    "math.min",
    "math.max",
    "math.abs",
    "math.floor",
    "math.mod",
    "assert",
    "print",
    "ChangeState",
    "table.foreach",
];

pub fn install(heap: &mut Heap) -> Result<(), VmError> {
    for n in NAMES {
        heap.register_native(n)?;
    }
    Ok(())
}

fn short(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

fn bad_arg<T>(n: usize, fname: &str, msg: &str) -> Result<T, VmError> {
    rt(format!("bad argument #{n} to '{}' ({msg})", short(fname)))
}

fn got(args: &[Value], i: usize) -> &'static str {
    args.get(i).map_or("no value", |v| v.type_name())
}

fn check_number(args: &[Value], i: usize, f: &str) -> Result<f32, VmError> {
    match args.get(i).and_then(|v| v.to_number()) {
        Some(n) => Ok(n),
        None => bad_arg(i + 1, f, &format!("number expected, got {}", got(args, i))),
    }
}

/// luaL_checkint: the C cast of lua_Number (truncation).
fn check_int(args: &[Value], i: usize, f: &str) -> Result<i64, VmError> {
    Ok(check_number(args, i, f)? as i32 as i64)
}

fn opt_int(args: &[Value], i: usize, f: &str, default: i64) -> Result<i64, VmError> {
    match args.get(i) {
        None | Some(Value::Nil) => Ok(default),
        _ => check_int(args, i, f),
    }
}

fn check_string(args: &[Value], i: usize, f: &str) -> Result<Vec<char>, VmError> {
    match args.get(i).and_then(|v| v.to_str()) {
        Some(s) => Ok(s.chars().collect()),
        None => bad_arg(i + 1, f, &format!("string expected, got {}", got(args, i))),
    }
}

fn check_table(args: &[Value], i: usize, f: &str) -> Result<TableId, VmError> {
    match args.get(i) {
        Some(Value::Table(t)) => Ok(*t),
        _ => bad_arg(i + 1, f, &format!("table expected, got {}", got(args, i))),
    }
}

/// lbaselib.c tostring without metamethods (tables and functions show their arena id, not an address).
pub fn to_display(v: &Value) -> String {
    match v {
        Value::Nil => "nil".into(),
        Value::Bool(b) => b.to_string(),
        Value::Num(_) | Value::Str(_) => v.to_str().map(|s| s.to_string()).unwrap_or_default(),
        Value::Table(t) => format!("table: {}", t.0),
        Value::Func(f) => format!("function: {}:{}", f.chunk, f.proto),
        Value::Native(n) => format!("function: builtin {}", n.0),
        Value::Userdata(u) => format!("userdata: {:?} {:016X} #{}", u.kind, u.handle, u.serial),
    }
}

pub fn call(it: &mut Interp, name: &str, args: &[Value]) -> Option<Result<Vec<Value>, VmError>> {
    let r = match name {
        "string.format" => format(args).map(|s| vec![Value::Str(s.into())]),
        "string.sub" => str_sub(args),
        "string.len" => check_string(args, 0, name).map(|s| vec![Value::Num(s.len() as f32)]),
        "table.getn" => check_table(args, 0, name)
            .and_then(|t| it.heap.table(t).map(|t| vec![Value::Num(t.border() as f32)])),
        "table.sort" => sort(it, args),
        "table.insert" => insert(it, args),
        "table.remove" => remove(it, args),
        "table.foreach" => foreach(it, args),
        "math.min" | "math.max" => min_max(args, name),
        "math.abs" => check_number(args, 0, name).map(|n| vec![Value::Num(n.abs())]),
        "math.floor" => check_number(args, 0, name).map(|n| vec![Value::Num(n.floor())]),
        "math.mod" => check_number(args, 0, name)
            .and_then(|a| check_number(args, 1, name).map(|b| vec![Value::Num(((a as f64) % (b as f64)) as f32)])),
        "assert" => match args.first() {
            None => bad_arg(1, name, "value expected"),
            Some(v) if v.truthy() => Ok(args.to_vec()),
            Some(_) => match args.get(1) {
                None | Some(Value::Nil) => rt("assertion failed!"),
                Some(m) => match m.to_str() {
                    Some(s) => rt(s.to_string()),
                    None => bad_arg(2, name, &format!("string expected, got {}", m.type_name())),
                },
            },
        },
        "print" => {
            let line = args.iter().map(to_display).collect::<Vec<_>>().join("\t");
            it.log(&line);
            Ok(Vec::new())
        }
        "ChangeState" => match args.first() {
            Some(Value::Str(s)) => {
                it.change_state = Some(s.clone());
                Ok(Vec::new())
            }
            _ => bad_arg(1, name, &format!("string expected, got {}", got(args, 0))),
        },
        _ => return None,
    };
    Some(r)
}

fn min_max(args: &[Value], name: &str) -> Result<Vec<Value>, VmError> {
    let mut m = check_number(args, 0, name)?;
    for i in 1..args.len() {
        let d = check_number(args, i, name)?;
        if (name == "math.min" && d < m) || (name == "math.max" && d > m) {
            m = d;
        }
    }
    Ok(vec![Value::Num(m)])
}

fn str_sub(args: &[Value]) -> Result<Vec<Value>, VmError> {
    let f = "string.sub";
    let s = check_string(args, 0, f)?;
    let l = s.len() as i64;
    let rel = |pos: i64| {
        let p = if pos < 0 { pos + l + 1 } else { pos };
        p.max(0)
    };
    let start = rel(check_int(args, 1, f)?).max(1);
    let end = rel(opt_int(args, 2, f, -1)?).min(l);
    let out: String = if start <= end { s[(start - 1) as usize..end as usize].iter().collect() } else { String::new() };
    Ok(vec![Value::Str(out.into())])
}

/// ltablib.c foreach: f(k, v) for every pair (the array part in order, then the hash part in our key order; retail's
/// node order is not reproduced), stopping at the first non-nil result, which it returns.
fn foreach(it: &mut Interp, args: &[Value]) -> Result<Vec<Value>, VmError> {
    let f = "table.foreach";
    let t = check_table(args, 0, f)?;
    let func = match args.get(1) {
        Some(v @ (Value::Func(_) | Value::Native(_))) => v.clone(),
        _ => return bad_arg(2, f, &format!("function expected, got {}", got(args, 1))),
    };
    let pairs: Vec<(Value, Value)> = {
        let table = it.heap.table(t)?;
        let array = table.array.iter().enumerate().map(|(i, v)| (Value::Num((i + 1) as f32), v.clone()));
        let hash = table.hash.iter().map(|(k, v)| (k.to_value(), v.clone()));
        array.chain(hash).filter(|(_, v)| !matches!(v, Value::Nil)).collect()
    };
    for (k, v) in pairs {
        let out = it.call(&func, vec![k, v])?;
        if let Some(r) = out.into_iter().next().filter(|r| !matches!(r, Value::Nil)) {
            return Ok(vec![r]);
        }
    }
    Ok(Vec::new())
}

fn insert(it: &mut Interp, args: &[Value]) -> Result<Vec<Value>, VmError> {
    let f = "table.insert";
    let t = check_table(args, 0, f)?;
    let mut e = it.heap.table(t)?.border() + 1;
    let pos = match args.len() {
        2 => e,
        3 => {
            let pos = check_int(args, 1, f)?;
            if pos > e {
                e = pos;
            }
            let table = it.heap.table_mut(t)?;
            let mut i = e;
            while i > pos {
                let v = table.get_int(i - 1);
                table.set_int(i, v);
                i -= 1;
            }
            pos
        }
        _ => return rt("wrong number of arguments to 'insert'"),
    };
    let v = args[args.len() - 1].clone();
    it.heap.table_mut(t)?.set_int(pos, v);
    Ok(Vec::new())
}

fn remove(it: &mut Interp, args: &[Value]) -> Result<Vec<Value>, VmError> {
    let f = "table.remove";
    let t = check_table(args, 0, f)?;
    let table = it.heap.table_mut(t)?;
    let e = table.border();
    let mut pos = opt_int(args, 1, f, e)?;
    if !(1 <= pos && pos <= e) {
        return Ok(Vec::new());
    }
    let out = table.get_int(pos);
    while pos < e {
        let v = table.get_int(pos + 1);
        table.set_int(pos, v);
        pos += 1;
    }
    table.set_int(e, Value::Nil);
    Ok(vec![out])
}

fn sort(it: &mut Interp, args: &[Value]) -> Result<Vec<Value>, VmError> {
    let f = "table.sort";
    let t = check_table(args, 0, f)?;
    let n = it.heap.table(t)?.border();
    let cmp = match args.get(1) {
        None | Some(Value::Nil) => None,
        Some(v @ (Value::Func(_) | Value::Native(_))) => Some(v.clone()),
        Some(v) => return bad_arg(2, f, &format!("function expected, got {}", v.type_name())),
    };
    let mut s = Sorter { it, t, cmp };
    s.auxsort(1, n)?;
    Ok(Vec::new())
}

struct Sorter<'i, 'a> {
    it: &'i mut Interp<'a>,
    t: TableId,
    cmp: Option<Value>,
}

impl Sorter<'_, '_> {
    fn get(&self, i: i64) -> Result<Value, VmError> {
        Ok(self.it.heap.table(self.t)?.get_int(i))
    }

    fn set(&mut self, i: i64, v: Value) -> Result<(), VmError> {
        self.it.heap.table_mut(self.t)?.set_int(i, v);
        Ok(())
    }

    fn swap(&mut self, i: i64, j: i64) -> Result<(), VmError> {
        let (a, b) = (self.get(i)?, self.get(j)?);
        self.set(i, b)?;
        self.set(j, a)
    }

    fn less(&mut self, a: &Value, b: &Value) -> Result<bool, VmError> {
        match self.cmp.clone() {
            Some(f) => Ok(self.it.call(&f, vec![a.clone(), b.clone()])?.first().is_some_and(|v| v.truthy())),
            None => compare(a, b, false),
        }
    }

    /// ltablib.c auxsort, step for step (it is not stable: ties land where 5.1 puts them).
    fn auxsort(&mut self, mut l: i64, mut u: i64) -> Result<(), VmError> {
        while l < u {
            let (al, au) = (self.get(l)?, self.get(u)?);
            if self.less(&au, &al)? {
                self.swap(l, u)?;
            }
            if u - l == 1 {
                break;
            }
            let mut i = (l + u) / 2;
            let (ai, al) = (self.get(i)?, self.get(l)?);
            if self.less(&ai, &al)? {
                self.swap(i, l)?;
            } else {
                let au = self.get(u)?;
                if self.less(&au, &ai)? {
                    self.swap(i, u)?;
                }
            }
            if u - l == 2 {
                break;
            }
            let pivot = self.get(i)?;
            self.swap(i, u - 1)?;
            i = l;
            let mut j = u - 1;
            loop {
                loop {
                    i += 1;
                    let ai = self.get(i)?;
                    if !self.less(&ai, &pivot)? {
                        break;
                    }
                    if i > u {
                        return rt("invalid order function for sorting");
                    }
                }
                loop {
                    j -= 1;
                    let aj = self.get(j)?;
                    if !self.less(&pivot, &aj)? {
                        break;
                    }
                    if j < l {
                        return rt("invalid order function for sorting");
                    }
                }
                if j < i {
                    break;
                }
                self.swap(i, j)?;
            }
            self.swap(u - 1, i)?;
            if i - l < u - i {
                j = l;
                i -= 1;
                l = i + 2;
            } else {
                j = i + 1;
                i = u;
                u = j - 2;
            }
            self.auxsort(j, i)?;
        }
        Ok(())
    }
}

fn pad(body: String, width: usize, left: bool, zero: bool) -> String {
    let n = body.chars().count();
    if n >= width {
        return body;
    }
    let fill = width - n;
    if left {
        return body + &" ".repeat(fill);
    }
    if zero {
        let split = body.find(|c: char| c.is_ascii_digit()).unwrap_or(0);
        let (sign, rest) = body.split_at(split);
        let rest_has_prefix = rest.starts_with("0x") || rest.starts_with("0X");
        let (pre, digits) = if rest_has_prefix { rest.split_at(2) } else { ("", rest) };
        return format!("{sign}{pre}{}{digits}", "0".repeat(fill));
    }
    " ".repeat(fill) + &body
}

fn sign_prefix(neg: bool, plus: bool, space: bool) -> &'static str {
    if neg {
        "-"
    } else if plus {
        "+"
    } else if space {
        " "
    } else {
        ""
    }
}

fn non_finite(x: f64, upper: bool) -> Option<String> {
    if x.is_finite() {
        return None;
    }
    let s = if x.is_nan() { "nan" } else { "inf" };
    Some(if upper { s.to_uppercase() } else { s.to_string() })
}

/// C `%.<prec>e` digits of |x| (finite): mantissa digits and the decimal exponent.
fn exp_form(x: f64, prec: usize) -> (String, i32) {
    let s = format!("{:.*e}", prec, x.abs());
    let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
    (m.to_string(), e.parse().unwrap_or(0))
}

fn exp_string(m: &str, e: i32, upper: bool) -> String {
    format!("{m}{}{}{:02}", if upper { 'E' } else { 'e' }, if e < 0 { '-' } else { '+' }, e.abs())
}

fn strip_zeros(s: &str) -> String {
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s.to_string()
    }
}

/// C `%g` of |x| for finite x (no sign), with `alt` = the `#` flag.
fn g_body(x: f64, prec: usize, upper: bool, alt: bool) -> String {
    let p = if prec == 0 { 1 } else { prec };
    let (_, e) = if x == 0.0 { (String::new(), 0) } else { exp_form(x, p - 1) };
    if (p as i32) > e && e >= -4 {
        let s = format!("{:.*}", (p as i32 - 1 - e) as usize, x.abs());
        if alt {
            if s.contains('.') { s } else { s + "." }
        } else {
            strip_zeros(&s)
        }
    } else {
        let (m, e) = exp_form(x, p - 1);
        let m = if alt {
            if m.contains('.') { m } else { m + "." }
        } else {
            strip_zeros(&m)
        };
        exp_string(&m, e, upper)
    }
}

/// `%.<prec>g` as C printf writes it (LUA_NUMBER_FMT is `%.14g`).
pub fn format_g(x: f64, prec: usize, upper: bool, alt: bool) -> String {
    let body = non_finite(x, upper).unwrap_or_else(|| g_body(x, prec, upper, alt));
    format!("{}{body}", sign_prefix(x.is_sign_negative(), false, false))
}

struct Spec {
    left: bool,
    plus: bool,
    space: bool,
    alt: bool,
    zero: bool,
    width: usize,
    prec: Option<usize>,
    conv: char,
    has_dot: bool,
}

fn add_quoted(s: &[char], out: &mut String) {
    out.push('"');
    for &c in s {
        match c {
            '"' | '\\' | '\n' => {
                out.push('\\');
                out.push(c);
            }
            '\r' => out.push_str("\\r"),
            '\0' => out.push_str("\\000"),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// lstrlib.c str_format.
pub fn format(args: &[Value]) -> Result<String, VmError> {
    let f = "string.format";
    let fmt = check_string(args, 0, f)?;
    let mut out = String::new();
    let mut arg = 0usize;
    let mut i = 0usize;
    while i < fmt.len() {
        let c = fmt[i];
        i += 1;
        if c != '%' {
            out.push(c);
            continue;
        }
        if fmt.get(i) == Some(&'%') {
            out.push('%');
            i += 1;
            continue;
        }
        arg += 1;
        let mut s = Spec {
            left: false,
            plus: false,
            space: false,
            alt: false,
            zero: false,
            width: 0,
            prec: None,
            conv: '\0',
            has_dot: false,
        };
        let flags_start = i;
        while let Some(&fc) = fmt.get(i) {
            match fc {
                '-' => s.left = true,
                '+' => s.plus = true,
                ' ' => s.space = true,
                '#' => s.alt = true,
                '0' => s.zero = true,
                _ => break,
            }
            i += 1;
        }
        if i - flags_start >= 6 {
            return rt("invalid format (repeated flags)");
        }
        let digit = |i: usize| fmt.get(i).is_some_and(|c| c.is_ascii_digit());
        let mut width = 0;
        for _ in 0..2 {
            if digit(i) {
                width = width * 10 + fmt[i].to_digit(10).unwrap_or(0) as usize;
                i += 1;
            }
        }
        s.width = width;
        if fmt.get(i) == Some(&'.') {
            s.has_dot = true;
            i += 1;
            let mut p = 0;
            for _ in 0..2 {
                if digit(i) {
                    p = p * 10 + fmt[i].to_digit(10).unwrap_or(0) as usize;
                    i += 1;
                }
            }
            s.prec = Some(p);
        }
        if digit(i) {
            return rt("invalid format (width or precision too long)");
        }
        s.conv = fmt.get(i).copied().unwrap_or('\0');
        i += 1;
        if arg >= args.len() && s.conv != '\0' && "cdiouxXeEfgGqs".contains(s.conv) {
            return bad_arg(arg + 1, f, "no value");
        }
        let piece = match s.conv {
            'c' => {
                let n = check_number(args, arg, f)? as i32;
                pad(char::from(n as u8).to_string(), s.width, s.left, false)
            }
            'd' | 'i' => {
                let n = check_number(args, arg, f)? as i32 as i64;
                let mut digits = n.unsigned_abs().to_string();
                if let Some(p) = s.prec {
                    if p == 0 && n == 0 {
                        digits.clear();
                    }
                    while digits.len() < p {
                        digits.insert(0, '0');
                    }
                }
                let body = format!("{}{digits}", sign_prefix(n < 0, s.plus, s.space));
                pad(body, s.width, s.left, s.zero && s.prec.is_none())
            }
            'o' | 'u' | 'x' | 'X' => {
                let n = check_number(args, arg, f)? as i64 as u32;
                let mut digits = match s.conv {
                    'o' => format!("{n:o}"),
                    'u' => n.to_string(),
                    'x' => format!("{n:x}"),
                    _ => format!("{n:X}"),
                };
                if let Some(p) = s.prec {
                    if p == 0 && n == 0 {
                        digits.clear();
                    }
                    while digits.len() < p {
                        digits.insert(0, '0');
                    }
                }
                if s.alt && n != 0 {
                    match s.conv {
                        'o' if !digits.starts_with('0') => digits.insert(0, '0'),
                        'x' => digits.insert_str(0, "0x"),
                        'X' => digits.insert_str(0, "0X"),
                        _ => {}
                    }
                }
                pad(digits, s.width, s.left, s.zero && s.prec.is_none())
            }
            'e' | 'E' | 'f' | 'g' | 'G' => {
                let x = check_number(args, arg, f)? as f64;
                let upper = s.conv.is_ascii_uppercase();
                let prec = s.prec.unwrap_or(6);
                let neg = x.is_sign_negative();
                let (body, finite) = match non_finite(x, upper) {
                    Some(b) => (b, false),
                    None => (
                        match s.conv {
                            'f' => {
                                let b = format!("{:.*}", prec, x.abs());
                                if s.alt && prec == 0 { b + "." } else { b }
                            }
                            'e' | 'E' => {
                                let (m, e) = exp_form(x, prec);
                                let m = if s.alt && prec == 0 { m + "." } else { m };
                                exp_string(&m, e, upper)
                            }
                            _ => g_body(x, prec, upper, s.alt),
                        },
                        true,
                    ),
                };
                let body = format!("{}{body}", sign_prefix(neg, s.plus, s.space));
                pad(body, s.width, s.left, s.zero && finite)
            }
            'q' => {
                let v = check_string(args, arg, f)?;
                add_quoted(&v, &mut out);
                continue;
            }
            's' => {
                let v = check_string(args, arg, f)?;
                if !s.has_dot && v.len() >= 100 {
                    v.iter().collect()
                } else {
                    let v: String = match s.prec {
                        Some(p) => v.iter().take(p).collect(),
                        None => v.iter().collect(),
                    };
                    pad(v, s.width, s.left, false)
                }
            }
            c => return rt(format!("invalid option '%{c}' to 'format'")),
        };
        out.push_str(&piece);
    }
    Ok(out)
}
