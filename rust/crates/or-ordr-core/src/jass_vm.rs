//! A faithful interpreter for the JASS subset `war3map-recovered.j` uses
//! (`notes/SPELL_LAYER_20261115.md`, FOUNDATION checkpoint 15).
//!
//! The map's spell bodies run as written: the interpreter parses `common.j` + `Blizzard.j` (engine
//! library, jassdoc commit 97aa8c57c2d519eeda6cb09e34a599f76d34bcdd) and the map script, runs the
//! map's own initialisation (`main`), and then executes trigger handlers on demand. Anything that
//! touches the simulated world (units, damage, positions, engine randomness) goes through
//! [`Host`]; a native neither the core nor the host models is an error, never a silent default,
//! except under the explicitly permissive initialisation host.
//!
//! Semantics follow the Warsmash JASS grammar (`jassparser/antlr-src/Jass.g4`, commit
//! f9e0aeed4be372d6016519d0e97b384aa873f374): `or` < `and` < `==`/`!=` < `<`/`>`/`<=`/`>=` <
//! `+`/`-` < `*`/`/` < unary `not`/`-`. Integers are 32-bit wrapping, reals are single precision.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::Arc;

/// Deterministic fast multiply-xor hasher for VM integer-keyed maps (`host_units`, `tables`,
/// `table_handle_refs`, `table_children`, `alliances`).
#[derive(Default)]
pub struct FxHasher(u64);

impl Hasher for FxHasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }

    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0.rotate_left(5) ^ u64::from(b)).wrapping_mul(0x517c_c1b7_2722_0a95);
        }
    }

    #[inline]
    fn write_u32(&mut self, i: u32) {
        self.0 = (self.0.rotate_left(5) ^ u64::from(i)).wrapping_mul(0x517c_c1b7_2722_0a95);
    }

    #[inline]
    fn write_i32(&mut self, i: i32) {
        self.write_u32(i as u32);
    }

    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.0 = (self.0.rotate_left(5) ^ i).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

pub type FxHashMap<K, V> = HashMap<K, V, BuildHasherDefault<FxHasher>>;

pub type FnId = u32;

/// One JASS value.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Int(i32),
    Real(f32),
    Bool(bool),
    Str(Arc<str>),
    /// A VM handle (unit, location, group, trigger, ...).
    Handle(u32),
    /// `function X`.
    Code(FnId),
    /// A `ConvertX(n)` engine constant (attack types, events, unit states, ...).
    Enum(i32),
}

impl Value {
    pub fn int(&self) -> i32 {
        match self {
            Value::Int(v) => *v,
            Value::Real(v) => *v as i32,
            Value::Enum(v) => *v,
            Value::Bool(b) => *b as i32,
            _ => 0,
        }
    }
    pub fn real(&self) -> f32 {
        match self {
            Value::Int(v) => *v as f32,
            Value::Real(v) => *v,
            _ => 0.0,
        }
    }
    pub fn truthy(&self) -> bool {
        matches!(self, Value::Bool(true))
    }
    pub fn handle(&self) -> Option<u32> {
        match self {
            Value::Handle(h) => Some(*h),
            _ => None,
        }
    }
    pub fn string(&self) -> String {
        match self {
            Value::Str(s) => s.to_string(),
            _ => String::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ty {
    Int,
    Real,
    Bool,
    Str,
    Code,
    Handle,
}

impl Ty {
    fn of(name: &str) -> Ty {
        match name {
            "integer" => Ty::Int,
            "real" => Ty::Real,
            "boolean" => Ty::Bool,
            "string" => Ty::Str,
            "code" => Ty::Code,
            _ => Ty::Handle,
        }
    }
    fn default(self) -> Value {
        match self {
            Ty::Int => Value::Int(0),
            Ty::Real => Value::Real(0.0),
            Ty::Bool => Value::Bool(false),
            _ => Value::Null,
        }
    }
    fn coerce(self, v: Value) -> Value {
        match (self, v) {
            (Ty::Real, Value::Int(i)) => Value::Real(i as f32),
            (_, v) => v,
        }
    }
}

#[derive(Clone, Debug)]
pub enum VmError {
    Parse { source: String, line: usize, msg: String },
    Unsupported(String),
    Runtime { line: usize, msg: String },
    OpLimit,
}

impl std::fmt::Display for VmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

// ---------------------------------------------------------------------------------------------
// AST

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Var {
    Local(u16),
    Global(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Or,
    And,
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
    Add,
    Sub,
    Mul,
    Div,
}

#[derive(Clone, Debug)]
pub enum Expr {
    Lit(Value),
    Var(Var),
    Index(Var, Box<Expr>),
    Call(Callee, Vec<Expr>),
    Code(FnId),
    Not(Box<Expr>),
    Neg(Box<Expr>),
    Bin(Op, Box<Expr>, Box<Expr>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Callee {
    Func(FnId),
    Native(u32),
}

#[derive(Clone, Debug)]
pub enum Stmt {
    Set(Var, Option<Expr>, Expr, Ty, usize),
    Call(Callee, Vec<Expr>, usize),
    If(Vec<(Expr, Vec<Stmt>)>, Vec<Stmt>, usize),
    Loop(Vec<Stmt>, usize),
    ExitWhen(Expr, usize),
    Return(Option<Expr>, usize),
}

#[derive(Clone, Debug)]
pub struct Func {
    pub name: String,
    /// Source index and the `function` / `endfunction` lines (1-based) for `:LINE` cites.
    pub source: u8,
    pub line: usize,
    pub end_line: usize,
    pub params: Vec<Ty>,
    pub returns: Option<Ty>,
    /// Local slot types (params first), array flag and name.
    pub locals: Vec<(Ty, bool, String)>,
    /// Pre-built default local frame (`clone_from` into a pooled `Vec<Slot>` on call).
    pub default_frame: Vec<Slot>,
    pub body: Vec<Stmt>,
}

#[derive(Clone, Debug)]
pub struct GlobalDecl {
    pub name: String,
    pub ty: Ty,
    pub array: bool,
    pub init: Option<Expr>,
    pub source: u8,
    pub line: usize,
}

/// The parsed program: engine library plus the map script.
#[derive(Debug)]
pub struct Program {
    pub sources: Vec<String>,
    pub funcs: Vec<Func>,
    pub func_index: HashMap<String, FnId>,
    pub globals: Vec<GlobalDecl>,
    pub global_index: HashMap<String, u32>,
    pub natives: Vec<String>,
    pub core_natives: Vec<CoreNative>,
    pub native_index: HashMap<String, u32>,
    /// Declared return type of each `native` (common.j), `None` for `returns nothing`.
    pub native_returns: HashMap<String, Option<Ty>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadDefault {
    Int,
    Real,
    Bool,
    Null,
}

/// Pre-classified VM dispatch tag for each declared JASS native (`Program::core_natives`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoreNative {
    I2R,
    R2I,
    I2S,
    R2S,
    S2I,
    S2R,
    StringLength,
    SubString,
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Atan2,
    SquareRoot,
    Pow,
    MathRound,
    Deg2Rad,
    Rad2Deg,
    Convert,
    GetHandleId,
    GetBJMaxPlayers,
    GetBJPlayerNeutralVictim,
    GetBJPlayerNeutralExtra,
    GetBJMaxPlayerSlots,
    GetPlayerNeutralPassive,
    GetPlayerNeutralAggressive,
    Player,
    GetPlayerId,
    Location,
    GetLocationX,
    GetLocationY,
    RemoveLocationOrRect,
    Rect,
    GetRectCenterX,
    GetRectCenterY,
    GetRectMinX,
    GetRectMinY,
    GetRectMaxX,
    GetRectMaxY,
    InitHashtable,
    Save(u32),
    Load(u32, LoadDefault),
    HaveSaved(u32),
    RemoveSaved(u32),
    FlushChildHashtable,
    FlushParentHashtable,
    CreateTrigger,
    ConditionOrFilter,
    And,
    Or,
    Not,
    TriggerAddCondition,
    TriggerAddAction,
    TriggerRemoveCondition,
    TriggerRemoveAction,
    DestroyTrigger,
    TriggerClearConditions,
    TriggerClearActions,
    TriggerRegisterPlayerUnitEvent,
    EnableTrigger,
    DisableTrigger,
    IsTriggerEnabled,
    TriggerEvaluate,
    TriggerExecute,
    GetTriggeringTrigger,
    ExecuteFunc,
    GetTriggerUnit,
    GetAttacker,
    GetFilterUnit,
    GetEnumUnit,
    GetTriggerEventId,
    GetTriggerPlayer,
    CreateTimer,
    TimerStart,
    PauseTimer,
    ResumeTimer,
    DestroyTimer,
    GetExpiredTimer,
    SetPlayerAlliance,
    GetPlayerAlliance,
    IsPlayerAlly,
    IsPlayerEnemy,
    IsUnitEnemy,
    IsUnitAlly,
    TimerGetTimeout,
    TimerGetElapsed,
    TimerGetRemaining,
    CreateGroup,
    DestroyGroup,
    GroupClear,
    GroupAddUnit,
    GroupRemoveUnit,
    IsUnitInGroup,
    FirstOfGroup,
    CountUnitsInGroup,
    ForGroup,
    Host,
}

impl CoreNative {
    pub fn classify(name: &str) -> Self {
        match name {
            "I2R" => Self::I2R,
            "R2I" => Self::R2I,
            "I2S" => Self::I2S,
            "R2S" => Self::R2S,
            "S2I" => Self::S2I,
            "S2R" => Self::S2R,
            "StringLength" => Self::StringLength,
            "SubString" => Self::SubString,
            "Sin" => Self::Sin,
            "Cos" => Self::Cos,
            "Tan" => Self::Tan,
            "Asin" => Self::Asin,
            "Acos" => Self::Acos,
            "Atan" => Self::Atan,
            "Atan2" => Self::Atan2,
            "SquareRoot" => Self::SquareRoot,
            "Pow" => Self::Pow,
            "MathRound" => Self::MathRound,
            "Deg2Rad" => Self::Deg2Rad,
            "Rad2Deg" => Self::Rad2Deg,
            "GetHandleId" => Self::GetHandleId,
            "GetBJMaxPlayers" => Self::GetBJMaxPlayers,
            "GetBJPlayerNeutralVictim" => Self::GetBJPlayerNeutralVictim,
            "GetBJPlayerNeutralExtra" => Self::GetBJPlayerNeutralExtra,
            "GetBJMaxPlayerSlots" => Self::GetBJMaxPlayerSlots,
            "GetPlayerNeutralPassive" => Self::GetPlayerNeutralPassive,
            "GetPlayerNeutralAggressive" => Self::GetPlayerNeutralAggressive,
            "Player" => Self::Player,
            "GetPlayerId" => Self::GetPlayerId,
            "Location" => Self::Location,
            "GetLocationX" => Self::GetLocationX,
            "GetLocationY" => Self::GetLocationY,
            "RemoveLocation" | "RemoveRect" => Self::RemoveLocationOrRect,
            "Rect" => Self::Rect,
            "GetRectCenterX" => Self::GetRectCenterX,
            "GetRectCenterY" => Self::GetRectCenterY,
            "GetRectMinX" => Self::GetRectMinX,
            "GetRectMinY" => Self::GetRectMinY,
            "GetRectMaxX" => Self::GetRectMaxX,
            "GetRectMaxY" => Self::GetRectMaxY,
            "InitHashtable" => Self::InitHashtable,
            "FlushChildHashtable" => Self::FlushChildHashtable,
            "FlushParentHashtable" => Self::FlushParentHashtable,
            "CreateTrigger" => Self::CreateTrigger,
            "Condition" | "Filter" => Self::ConditionOrFilter,
            "And" => Self::And,
            "Or" => Self::Or,
            "Not" => Self::Not,
            "TriggerAddCondition" => Self::TriggerAddCondition,
            "TriggerAddAction" => Self::TriggerAddAction,
            "TriggerRemoveCondition" => Self::TriggerRemoveCondition,
            "TriggerRemoveAction" => Self::TriggerRemoveAction,
            "DestroyTrigger" => Self::DestroyTrigger,
            "TriggerClearConditions" => Self::TriggerClearConditions,
            "TriggerClearActions" => Self::TriggerClearActions,
            "TriggerRegisterPlayerUnitEvent" => Self::TriggerRegisterPlayerUnitEvent,
            "EnableTrigger" => Self::EnableTrigger,
            "DisableTrigger" => Self::DisableTrigger,
            "IsTriggerEnabled" => Self::IsTriggerEnabled,
            "TriggerEvaluate" => Self::TriggerEvaluate,
            "TriggerExecute" => Self::TriggerExecute,
            "GetTriggeringTrigger" => Self::GetTriggeringTrigger,
            "ExecuteFunc" => Self::ExecuteFunc,
            "GetTriggerUnit" => Self::GetTriggerUnit,
            "GetAttacker" => Self::GetAttacker,
            "GetFilterUnit" => Self::GetFilterUnit,
            "GetEnumUnit" => Self::GetEnumUnit,
            "GetTriggerEventId" => Self::GetTriggerEventId,
            "GetTriggerPlayer" => Self::GetTriggerPlayer,
            "CreateTimer" => Self::CreateTimer,
            "TimerStart" => Self::TimerStart,
            "PauseTimer" => Self::PauseTimer,
            "ResumeTimer" => Self::ResumeTimer,
            "DestroyTimer" => Self::DestroyTimer,
            "GetExpiredTimer" => Self::GetExpiredTimer,
            "SetPlayerAlliance" => Self::SetPlayerAlliance,
            "GetPlayerAlliance" => Self::GetPlayerAlliance,
            "IsPlayerAlly" => Self::IsPlayerAlly,
            "IsPlayerEnemy" => Self::IsPlayerEnemy,
            "IsUnitEnemy" => Self::IsUnitEnemy,
            "IsUnitAlly" => Self::IsUnitAlly,
            "TimerGetTimeout" => Self::TimerGetTimeout,
            "TimerGetElapsed" => Self::TimerGetElapsed,
            "TimerGetRemaining" => Self::TimerGetRemaining,
            "CreateGroup" => Self::CreateGroup,
            "DestroyGroup" => Self::DestroyGroup,
            "GroupClear" => Self::GroupClear,
            "GroupAddUnit" => Self::GroupAddUnit,
            "GroupRemoveUnit" => Self::GroupRemoveUnit,
            "IsUnitInGroup" => Self::IsUnitInGroup,
            "FirstOfGroup" => Self::FirstOfGroup,
            "CountUnitsInGroup" => Self::CountUnitsInGroup,
            "ForGroup" => Self::ForGroup,
            c if c.starts_with("Convert") => Self::Convert,
            c if c.starts_with("Save") && c != "SaveGame" && c != "SaveGameExists" => {
                Self::Save(table_store(c))
            }
            c if c.starts_with("Load") && c != "LoadGame" => Self::Load(
                table_store(c),
                match c {
                    "LoadInteger" => LoadDefault::Int,
                    "LoadReal" => LoadDefault::Real,
                    "LoadBoolean" => LoadDefault::Bool,
                    _ => LoadDefault::Null,
                },
            ),
            c if c.starts_with("HaveSaved") => Self::HaveSaved(table_store(c)),
            c if c.starts_with("RemoveSaved") => Self::RemoveSaved(table_store(c)),
            _ => Self::Host,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Lexer

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Id(String),
    Int(i32),
    Real(f32),
    Str(String),
    Sym(&'static str),
}

type Lines = Vec<(usize, Vec<Tok>)>;

/// Strip `//` and `/* */` comments, then split into (line, tokens).
/// Low bits of a hashtable key's first component: the hashtable handle (the top bits carry the
/// value store, see [`table_store`]).
const TABLE_HANDLE_MASK: u32 = 0x0FFF_FFFF;

/// Top bits of a key in a hashtable's handle store (`SaveTriggerHandle`, `LoadUnitHandle`, ...).
pub const TABLE_STORE_HANDLE: u32 = 4 << 28;

/// Store of a hashtable native (`SaveInteger`, `LoadUnitHandle`, `HaveSavedString`,
/// `RemoveSavedReal`, ...) folded into the top bits of the table key: integer, real, boolean,
/// string, or handle (all handle types share one store).
pub(crate) fn table_store(native: &str) -> u32 {
    let store = if native.ends_with("Handle") {
        4
    } else if native.ends_with("Integer") {
        0
    } else if native.ends_with("Real") {
        1
    } else if native.ends_with("Boolean") {
        2
    } else if native.ends_with("Str") || native.ends_with("String") {
        3
    } else {
        4
    };
    store << 28
}

fn lex(text: &str) -> Result<Lines, (usize, String)> {
    let chars: Vec<char> = text.chars().collect();
    let mut lines: Lines = Vec::new();
    let mut cur: Vec<Tok> = Vec::new();
    let mut line = 1usize;
    let mut tok_line = 1usize;
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if cur.is_empty() {
            tok_line = line;
        }
        if c == '\n' {
            if !cur.is_empty() {
                lines.push((tok_line, std::mem::take(&mut cur)));
            }
            line += 1;
            i += 1;
            continue;
        }
        if c == '\r' || c == ' ' || c == '\t' {
            i += 1;
            continue;
        }
        if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if c == '/' && chars.get(i + 1) == Some(&'*') {
            if !cur.is_empty() {
                lines.push((tok_line, std::mem::take(&mut cur)));
            }
            i += 2;
            while i < chars.len() && !(chars[i] == '*' && chars.get(i + 1) == Some(&'/')) {
                if chars[i] == '\n' {
                    line += 1;
                }
                i += 1;
            }
            i += 2;
            continue;
        }
        if c == '"' {
            let mut s = String::new();
            i += 1;
            while i < chars.len() && chars[i] != '"' {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    i += 1;
                    s.push(match chars[i] {
                        'n' => '\n',
                        't' => '\t',
                        'r' => '\r',
                        other => other,
                    });
                } else {
                    if chars[i] == '\n' {
                        line += 1;
                    }
                    s.push(chars[i]);
                }
                i += 1;
            }
            i += 1;
            cur.push(Tok::Str(s));
            continue;
        }
        if c == '\'' {
            let mut v: u32 = 0;
            i += 1;
            while i < chars.len() && chars[i] != '\'' {
                v = (v << 8) | (chars[i] as u32 & 0xff);
                i += 1;
            }
            i += 1;
            cur.push(Tok::Int(v as i32));
            continue;
        }
        if c == '$' || (c == '0' && matches!(chars.get(i + 1), Some('x') | Some('X'))) {
            i += if c == '$' { 1 } else { 2 };
            let start = i;
            while i < chars.len() && chars[i].is_ascii_hexdigit() {
                i += 1;
            }
            let s: String = chars[start..i].iter().collect();
            let v = u32::from_str_radix(&s, 16).map_err(|e| (line, format!("hex {s}: {e}")))?;
            cur.push(Tok::Int(v as i32));
            continue;
        }
        if c.is_ascii_digit() || (c == '.' && chars.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
            let start = i;
            let mut real = false;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                real |= chars[i] == '.';
                i += 1;
            }
            let s: String = chars[start..i].iter().collect();
            if real {
                let v: f32 = s.parse().map_err(|e| (line, format!("real {s}: {e}")))?;
                cur.push(Tok::Real(v));
            } else if s.len() > 1 && s.starts_with('0') {
                let v = u32::from_str_radix(&s[1..], 8).map_err(|e| (line, format!("octal {s}: {e}")))?;
                cur.push(Tok::Int(v as i32));
            } else {
                let v: u64 = s.parse().map_err(|e| (line, format!("int {s}: {e}")))?;
                cur.push(Tok::Int(v as u32 as i32));
            }
            continue;
        }
        if c.is_ascii_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            cur.push(Tok::Id(chars[start..i].iter().collect()));
            continue;
        }
        let two: String = chars[i..(i + 2).min(chars.len())].iter().collect();
        if let Some(s) = ["==", "!=", "<=", ">="].iter().find(|s| **s == two) {
            cur.push(Tok::Sym(s));
            i += 2;
            continue;
        }
        let sym = match c {
            '=' => "=",
            '<' => "<",
            '>' => ">",
            '+' => "+",
            '-' => "-",
            '*' => "*",
            '/' => "/",
            '(' => "(",
            ')' => ")",
            '[' => "[",
            ']' => "]",
            ',' => ",",
            _ => return Err((line, format!("unexpected char {c:?}"))),
        };
        cur.push(Tok::Sym(sym));
        i += 1;
    }
    if !cur.is_empty() {
        lines.push((tok_line, cur));
    }
    Ok(lines)
}

// ---------------------------------------------------------------------------------------------
// Parser

struct Scope<'a> {
    prog: &'a mut Program,
    locals: Vec<(Ty, bool, String)>,
}

impl Scope<'_> {
    fn lookup(&self, name: &str) -> Option<(Var, Ty)> {
        if let Some(i) = self.locals.iter().position(|l| l.2 == name) {
            return Some((Var::Local(i as u16), self.locals[i].0));
        }
        self.prog
            .global_index
            .get(name)
            .map(|g| (Var::Global(*g), self.prog.globals[*g as usize].ty))
    }
    fn callee(&mut self, name: &str) -> Callee {
        if let Some(f) = self.prog.func_index.get(name) {
            return Callee::Func(*f);
        }
        Callee::Native(self.prog.native_id(name))
    }
}

struct Cursor<'t> {
    toks: &'t [Tok],
    pos: usize,
}

impl<'t> Cursor<'t> {
    fn peek(&self) -> Option<&'t Tok> {
        self.toks.get(self.pos)
    }
    fn next(&mut self) -> Option<&'t Tok> {
        let t = self.toks.get(self.pos);
        self.pos += 1;
        t
    }
    fn is_sym(&self, s: &str) -> bool {
        matches!(self.peek(), Some(Tok::Sym(x)) if *x == s)
    }
    fn is_id(&self, s: &str) -> bool {
        matches!(self.peek(), Some(Tok::Id(x)) if x == s)
    }
    fn expect_sym(&mut self, s: &str) -> Result<(), String> {
        if self.is_sym(s) {
            self.pos += 1;
            Ok(())
        } else {
            Err(format!("expected {s:?}, got {:?}", self.peek()))
        }
    }
    fn ident(&mut self) -> Result<String, String> {
        match self.next() {
            Some(Tok::Id(s)) => Ok(s.clone()),
            other => Err(format!("expected identifier, got {other:?}")),
        }
    }
}

const LEVELS: [&[(&str, Op)]; 6] = [
    &[("or", Op::Or)],
    &[("and", Op::And)],
    &[("==", Op::Eq), ("!=", Op::Ne)],
    &[("<", Op::Lt), (">", Op::Gt), ("<=", Op::Le), (">=", Op::Ge)],
    &[("+", Op::Add), ("-", Op::Sub)],
    &[("*", Op::Mul), ("/", Op::Div)],
];

fn parse_expr(c: &mut Cursor, s: &mut Scope) -> Result<Expr, String> {
    parse_bin(c, s, 0)
}

fn parse_bin(c: &mut Cursor, s: &mut Scope, level: usize) -> Result<Expr, String> {
    if level == LEVELS.len() {
        return parse_base(c, s);
    }
    let mut lhs = parse_bin(c, s, level + 1)?;
    loop {
        let op = match c.peek() {
            Some(Tok::Sym(x)) => LEVELS[level].iter().find(|(t, _)| t == x).map(|p| p.1),
            Some(Tok::Id(x)) => LEVELS[level].iter().find(|(t, _)| t == x).map(|p| p.1),
            _ => None,
        };
        let Some(op) = op else { break };
        c.pos += 1;
        let rhs = parse_bin(c, s, level + 1)?;
        lhs = Expr::Bin(op, Box::new(lhs), Box::new(rhs));
    }
    Ok(lhs)
}

fn parse_args(c: &mut Cursor, s: &mut Scope) -> Result<Vec<Expr>, String> {
    c.expect_sym("(")?;
    let mut args = Vec::new();
    if c.is_sym(")") {
        c.pos += 1;
        return Ok(args);
    }
    loop {
        args.push(parse_expr(c, s)?);
        if c.is_sym(",") {
            c.pos += 1;
            continue;
        }
        c.expect_sym(")")?;
        return Ok(args);
    }
}

fn parse_base(c: &mut Cursor, s: &mut Scope) -> Result<Expr, String> {
    match c.next().cloned() {
        Some(Tok::Int(v)) => Ok(Expr::Lit(Value::Int(v))),
        Some(Tok::Real(v)) => Ok(Expr::Lit(Value::Real(v))),
        Some(Tok::Str(v)) => Ok(Expr::Lit(Value::Str(Arc::from(v.as_str())))),
        Some(Tok::Sym("(")) => {
            let e = parse_expr(c, s)?;
            c.expect_sym(")")?;
            Ok(e)
        }
        Some(Tok::Sym("-")) => Ok(Expr::Neg(Box::new(parse_base(c, s)?))),
        Some(Tok::Id(id)) => match id.as_str() {
            "not" => Ok(Expr::Not(Box::new(parse_base(c, s)?))),
            "true" => Ok(Expr::Lit(Value::Bool(true))),
            "false" => Ok(Expr::Lit(Value::Bool(false))),
            "null" => Ok(Expr::Lit(Value::Null)),
            "function" => {
                let name = c.ident()?;
                let f = *s.prog.func_index.get(&name).ok_or_else(|| format!("unknown function {name}"))?;
                Ok(Expr::Code(f))
            }
            _ => {
                if c.is_sym("(") {
                    let callee = s.callee(&id);
                    let args = parse_args(c, s)?;
                    Ok(Expr::Call(callee, args))
                } else if c.is_sym("[") {
                    c.pos += 1;
                    let idx = parse_expr(c, s)?;
                    c.expect_sym("]")?;
                    let (v, _) = s.lookup(&id).ok_or_else(|| format!("unknown array {id}"))?;
                    Ok(Expr::Index(v, Box::new(idx)))
                } else {
                    let (v, _) = s.lookup(&id).ok_or_else(|| format!("unknown variable {id}"))?;
                    Ok(Expr::Var(v))
                }
            }
        },
        other => Err(format!("unexpected token {other:?}")),
    }
}

fn head(toks: &[Tok]) -> &str {
    match toks.first() {
        Some(Tok::Id(x)) => x.as_str(),
        _ => "",
    }
}

impl Program {
    fn native_id(&mut self, name: &str) -> u32 {
        if let Some(i) = self.native_index.get(name) {
            return *i;
        }
        let i = self.natives.len() as u32;
        self.core_natives.push(CoreNative::classify(name));
        self.natives.push(name.to_owned());
        self.native_index.insert(name.to_owned(), i);
        i
    }

    /// Parse `(label, text)` sources in order (engine library first, map last).
    pub fn parse(sources: &[(&str, &str)]) -> Result<Program, VmError> {
        let mut prog = Program {
            sources: sources.iter().map(|s| s.0.to_owned()).collect(),
            funcs: Vec::new(),
            func_index: HashMap::new(),
            globals: Vec::new(),
            global_index: HashMap::new(),
            natives: Vec::new(),
            core_natives: Vec::new(),
            native_index: HashMap::new(),
            native_returns: HashMap::new(),
        };
        let mut lexed = Vec::new();
        for (label, text) in sources {
            let lines = lex(text).map_err(|(line, msg)| VmError::Parse { source: (*label).to_owned(), line, msg })?;
            lexed.push(lines);
        }
        // Pass 1: every function name, so forward references and `function X` resolve.
        for (si, lines) in lexed.iter().enumerate() {
            for (line, toks) in lines {
                let k = usize::from(head(toks) == "constant");
                if let (Some(Tok::Id(kw)), Some(Tok::Id(name))) = (toks.get(k), toks.get(k + 1)) {
                    if kw == "function" {
                        let id = prog.funcs.len() as FnId;
                        prog.func_index.entry(name.clone()).or_insert(id);
                        prog.funcs.push(Func {
                            name: name.clone(),
                            source: si as u8,
                            line: *line,
                            end_line: *line,
                            params: Vec::new(),
                            returns: None,
                            locals: Vec::new(),
                            default_frame: Vec::new(),
                            body: Vec::new(),
                        });
                    }
                }
            }
        }
        // Pass 2: globals in order, then function bodies.
        let mut fn_cursor = 0usize;
        for (si, lines) in lexed.iter().enumerate() {
            let label = sources[si].0;
            let perr = |line: usize, msg: String| VmError::Parse { source: label.to_owned(), line, msg };
            let mut i = 0usize;
            while i < lines.len() {
                let (line, toks) = (lines[i].0, &lines[i].1);
                match head(toks) {
                    "globals" => {
                        i += 1;
                        while i < lines.len() && head(&lines[i].1) != "endglobals" {
                            let (gl, gt) = (lines[i].0, &lines[i].1);
                            let mut c = Cursor { toks: gt, pos: 0 };
                            if c.is_id("constant") {
                                c.pos += 1;
                            }
                            let ty = Ty::of(&c.ident().map_err(|m| perr(gl, m))?);
                            let array = c.is_id("array");
                            if array {
                                c.pos += 1;
                            }
                            let name = c.ident().map_err(|m| perr(gl, m))?;
                            let gid = prog.globals.len() as u32;
                            prog.global_index.insert(name.clone(), gid);
                            prog.globals.push(GlobalDecl { name, ty, array, init: None, source: si as u8, line: gl });
                            if c.is_sym("=") {
                                c.pos += 1;
                                let mut scope = Scope { prog: &mut prog, locals: Vec::new() };
                                let e = parse_expr(&mut c, &mut scope).map_err(|m| perr(gl, m))?;
                                prog.globals[gid as usize].init = Some(e);
                            }
                            i += 1;
                        }
                        i += 1;
                    }
                    "type" => i += 1,
                    "native" | "constant" if head(toks) == "native" || matches!(toks.get(1), Some(Tok::Id(x)) if x == "native") => {
                        let k = usize::from(head(toks) == "constant") + 1;
                        if let Some(Tok::Id(n)) = toks.get(k) {
                            prog.native_id(n);
                            let ret = toks.iter().position(|t| matches!(t, Tok::Id(x) if x == "returns"));
                            if let Some(Tok::Id(r)) = ret.and_then(|p| toks.get(p + 1)) {
                                prog.native_returns.insert(n.clone(), (r != "nothing").then(|| Ty::of(r)));
                            }
                        }
                        i += 1;
                    }
                    "function" | "constant" => {
                        let fid = fn_cursor;
                        fn_cursor += 1;
                        let mut c = Cursor { toks, pos: usize::from(head(toks) == "constant") + 2 };
                        if !c.is_id("takes") {
                            return Err(perr(line, "expected takes".into()));
                        }
                        c.pos += 1;
                        let mut locals = Vec::new();
                        let mut params = Vec::new();
                        if c.is_id("nothing") {
                            c.pos += 1;
                        } else {
                            loop {
                                let ty = Ty::of(&c.ident().map_err(|m| perr(line, m))?);
                                let name = c.ident().map_err(|m| perr(line, m))?;
                                params.push(ty);
                                locals.push((ty, false, name));
                                if c.is_sym(",") {
                                    c.pos += 1;
                                } else {
                                    break;
                                }
                            }
                        }
                        if !c.is_id("returns") {
                            return Err(perr(line, "expected returns".into()));
                        }
                        c.pos += 1;
                        let rname = c.ident().map_err(|m| perr(line, m))?;
                        let returns = (rname != "nothing").then(|| Ty::of(&rname));
                        i += 1;
                        let mut scope = Scope { prog: &mut prog, locals };
                        let (body, end) = parse_block(lines, &mut i, &mut scope, &["endfunction"]).map_err(|(l, m)| perr(l, m))?;
                        let locals = std::mem::take(&mut scope.locals);
                        let default_frame = locals
                            .iter()
                            .map(|(ty, arr, _)| {
                                if *arr {
                                    Slot::Array(Box::new((FxHashMap::default(), ty.default())))
                                } else {
                                    Slot::Scalar(ty.default())
                                }
                            })
                            .collect();
                        let f = &mut prog.funcs[fid];
                        f.params = params;
                        f.returns = returns;
                        f.locals = locals;
                        f.default_frame = default_frame;
                        f.body = body;
                        f.end_line = lines[end].0;
                        i = end + 1;
                    }
                    other => return Err(perr(line, format!("unexpected top-level {other:?}"))),
                }
            }
        }
        Ok(prog)
    }

    /// The zero value of a native's declared return type (permissive initialisation only).
    pub fn native_default(&self, name: &str) -> Value {
        self.native_returns.get(name).copied().flatten().map(|t| t.default()).unwrap_or(Value::Null)
    }

    pub fn func(&self, name: &str) -> Option<FnId> {
        self.func_index.get(name).copied()
    }
}

/// Parse statements until one of `ends` heads; returns the body and the end line's index.
fn parse_block(lines: &Lines, i: &mut usize, s: &mut Scope, ends: &[&str]) -> Result<(Vec<Stmt>, usize), (usize, String)> {
    let mut body = Vec::new();
    while *i < lines.len() {
        let (line, toks) = (lines[*i].0, &lines[*i].1);
        let h = head(toks);
        if ends.contains(&h) {
            return Ok((body, *i));
        }
        let mut c = Cursor { toks, pos: 1 };
        let e = |m: String| (line, m);
        match h {
            "local" => {
                let ty = Ty::of(&c.ident().map_err(e)?);
                let array = c.is_id("array");
                if array {
                    c.pos += 1;
                }
                let name = c.ident().map_err(e)?;
                if c.is_sym("=") {
                    c.pos += 1;
                    // The initialiser is evaluated before the local exists.
                    let v = parse_expr(&mut c, s).map_err(e)?;
                    s.locals.push((ty, array, name));
                    let slot = Var::Local((s.locals.len() - 1) as u16);
                    body.push(Stmt::Set(slot, None, v, ty, line));
                } else {
                    s.locals.push((ty, array, name));
                }
                *i += 1;
            }
            "set" => {
                let name = c.ident().map_err(e)?;
                let (var, ty) = s.lookup(&name).ok_or_else(|| e(format!("unknown variable {name}")))?;
                let idx = if c.is_sym("[") {
                    c.pos += 1;
                    let x = parse_expr(&mut c, s).map_err(e)?;
                    c.expect_sym("]").map_err(e)?;
                    Some(x)
                } else {
                    None
                };
                c.expect_sym("=").map_err(e)?;
                let v = parse_expr(&mut c, s).map_err(e)?;
                body.push(Stmt::Set(var, idx, v, ty, line));
                *i += 1;
            }
            "call" => {
                let name = c.ident().map_err(e)?;
                let callee = s.callee(&name);
                let args = parse_args(&mut c, s).map_err(e)?;
                body.push(Stmt::Call(callee, args, line));
                *i += 1;
            }
            "debug" => *i += 1,
            "return" => {
                let v = if c.peek().is_some() { Some(parse_expr(&mut c, s).map_err(e)?) } else { None };
                body.push(Stmt::Return(v, line));
                *i += 1;
            }
            "exitwhen" => {
                let v = parse_expr(&mut c, s).map_err(e)?;
                body.push(Stmt::ExitWhen(v, line));
                *i += 1;
            }
            "loop" => {
                *i += 1;
                let (inner, end) = parse_block(lines, i, s, &["endloop"])?;
                *i = end + 1;
                body.push(Stmt::Loop(inner, line));
            }
            "if" => {
                let mut arms = Vec::new();
                let mut els = Vec::new();
                let mut cond = parse_expr(&mut c, s).map_err(e)?;
                *i += 1;
                loop {
                    let (inner, end) = parse_block(lines, i, s, &["elseif", "else", "endif"])?;
                    arms.push((cond, inner));
                    let (eline, etoks) = (lines[end].0, &lines[end].1);
                    *i = end + 1;
                    match head(etoks) {
                        "elseif" => {
                            let mut ec = Cursor { toks: etoks, pos: 1 };
                            cond = parse_expr(&mut ec, s).map_err(|m| (eline, m))?;
                        }
                        "else" => {
                            let (inner, end2) = parse_block(lines, i, s, &["endif"])?;
                            els = inner;
                            *i = end2 + 1;
                            break;
                        }
                        _ => break,
                    }
                }
                body.push(Stmt::If(arms, els, line));
            }
            other => return Err((line, format!("unknown statement {other:?}"))),
        }
    }
    Err((lines.last().map(|l| l.0).unwrap_or(0), format!("missing {ends:?}")))
}

// ---------------------------------------------------------------------------------------------
// Runtime state

/// Variable storage: a scalar, or a boxed sparse array with its element default so scalar slots
/// stay 24 bytes in `VmState::globals` and local frames.
#[derive(Clone, Debug)]
pub enum Slot {
    Scalar(Value),
    Array(Box<(FxHashMap<i32, Value>, Value)>),
}

/// One unit the VM knows: host-backed (army, lane, stage) or VM-owned (dummies).
/// Copy-on-write `Arc<BTreeMap<i32, i32>>` wrapper for unit ability-level maps on [`VmUnit`] and
/// [`crate::spell::WorldUnit`]. Sharing unchanged ability maps across `spell_world`, `present`,
/// and `Undo::Unit` avoids millions of `BTreeMap` clones per episode, while `PartialEq` short-circuits
/// via `Arc::ptr_eq`.
#[derive(Clone, Debug, Default, Eq)]
pub struct AbilityMap(Arc<BTreeMap<i32, i32>>);

impl AbilityMap {
    pub fn new(map: BTreeMap<i32, i32>) -> Self {
        Self(Arc::new(map))
    }

    pub fn insert(&mut self, key: i32, value: i32) -> Option<i32> {
        Arc::make_mut(&mut self.0).insert(key, value)
    }

    pub fn remove(&mut self, key: &i32) -> Option<i32> {
        Arc::make_mut(&mut self.0).remove(key)
    }

    pub fn clear(&mut self) {
        Arc::make_mut(&mut self.0).clear();
    }
}

impl PartialEq for AbilityMap {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || *self.0 == *other.0
    }
}

impl std::ops::Deref for AbilityMap {
    type Target = BTreeMap<i32, i32>;

    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl From<BTreeMap<i32, i32>> for AbilityMap {
    fn from(map: BTreeMap<i32, i32>) -> Self {
        Self::new(map)
    }
}

impl FromIterator<(i32, i32)> for AbilityMap {
    fn from_iter<I: IntoIterator<Item = (i32, i32)>>(iter: I) -> Self {
        Self::new(iter.into_iter().collect())
    }
}

impl Extend<(i32, i32)> for AbilityMap {
    fn extend<T: IntoIterator<Item = (i32, i32)>>(&mut self, iter: T) {
        Arc::make_mut(&mut self.0).extend(iter);
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct VmUnit {
    /// Host identity for host-backed units; `None` for VM-created units.
    pub host_key: Option<u64>,
    pub type_id: i32,
    pub owner: i32,
    pub x: f32,
    pub y: f32,
    pub facing: f32,
    pub abilities: AbilityMap,
    pub user_data: i32,
    pub removed: bool,
    pub timed_life: Option<f32>,
    /// The unit's current order id (`GetUnitCurrentOrder`), 0 when it has none (FOUNDATION
    /// checkpoint 22). A script dummy carries the order the port issued to it; a world body never
    /// does, because the port issues no order to one (the host answers that read as unmodelled).
    pub order: i32,
    /// FOUNDATION checkpoint 55: the **target** of the order in [`Self::order`], when the script
    /// named one - the engine's explicit `goalentity` (`engine-external:attack-order`: "The explicit
    /// `goalentity` remains the target while legal; automatic target search is a separate path").
    /// It is a **world body's** key ([`crate::spell::body_key`]/`crate::spell::lane_key`), which is
    /// the only target kind a port handler orders a body at; an order that names no body leaves it
    /// `None`. Read before the engine's own acquisition
    /// ([`crate::spell::WorldHost::check_armed`]).
    pub order_target: Option<u64>,
    /// FOUNDATION checkpoint 23: the current fly height a script dummy has been set to
    /// (`SetUnitFlyHeight`/`GetUnitFlyHeight`, common.j :17084). A world body's height is the
    /// episode's, so the host refuses to read one.
    pub fly_height: f32,
    /// FOUNDATION checkpoint 23: `KillUnit` (:16810) on a script dummy. The only reader is
    /// `IsUnitType(UNIT_TYPE_DEAD)`; a removed dummy (`removed`) keeps its own reason.
    pub dead: bool,
    /// FOUNDATION checkpoint 52: the movement speed the script wrote with `SetUnitMoveSpeed`, when
    /// it wrote one. A dummy's own `umvs` is the type's number ([`crate::spell::SpellLayer::speeds`]);
    /// this is the write that supersedes it, and the speed a `move` order walks at.
    pub move_speed: Option<f32>,
    /// FOUNDATION checkpoint 31: the game time the unit was created at. A transient dummy aura is
    /// emitted for the dummy a dispatch creates, so a dummy left in the VM by an earlier dispatch
    /// cannot restart its own aura; the creation time is what tells them apart.
    pub born: f64,
}

#[derive(Clone, Debug, Default)]
pub struct TriggerObj {
    pub conditions: Vec<Value>,
    pub actions: Vec<FnId>,
    pub enabled: bool,
    /// (event enum, player index or -1 for any) registrations.
    pub player_unit_events: Vec<(i32, i32)>,
    /// (unit handle, event enum) registrations: `TriggerRegisterUnitEvent` (common.j :15715),
    /// FOUNDATION checkpoint 22. Kept on the trigger object, so the undo journal restores it with
    /// the rest of the handle.
    pub unit_events: Vec<(u32, i32)>,
}

#[derive(Clone, Debug)]
pub enum HandleObj {
    Free,
    Player(i32),
    Unit(u32),
    Location(f32, f32),
    Rect(f32, f32, f32, f32),
    Group(Vec<u32>),
    Hashtable,
    Trigger(TriggerObj),
    BoolExpr(BoolExpr),
    Timer(TimerObj),
    Opaque(String),
}

/// A `timer` handle. `due` is the game-clock expiry while running; `paused` keeps the remaining
/// time for `ResumeTimer` (common.j `TimerStart`/`PauseTimer`/`ResumeTimer`).
#[derive(Clone, Debug, Default)]
pub struct TimerObj {
    pub due: Option<f64>,
    pub timeout: f32,
    pub periodic: bool,
    pub func: Option<FnId>,
    pub started: f64,
    pub paused: Option<f64>,
    /// Start order: equal expiries fire in the order the timers were started.
    pub seq: u64,
}

#[derive(Clone, Debug)]
pub enum BoolExpr {
    Func(FnId),
    And(u32, u32),
    Or(u32, u32),
    Not(u32),
}

/// Event context of the running trigger thread.
#[derive(Clone, Debug, Default)]
pub struct EventCtx {
    pub trigger_unit: Option<u32>,
    pub attacker: Option<u32>,
    pub filter_unit: Option<u32>,
    pub enum_unit: Option<u32>,
    pub triggering_trigger: Option<u32>,
    pub event_id: i32,
    pub trigger_player: Option<i32>,
    pub expired_timer: Option<u32>,
    /// FOUNDATION checkpoint 22: `EVENT_UNIT_DAMAGED` data, read by `GetEventDamage` (:15724) and
    /// `GetEventDamageSource` (:15731).
    pub damage: f32,
    pub damage_source: Option<u32>,
    /// FOUNDATION checkpoint 22: `EVENT_UNIT_ISSUED_ORDER` / `EVENT_UNIT_ISSUED_POINT_ORDER` /
    /// `EVENT_UNIT_ISSUED_TARGET_ORDER` data, read by `GetIssuedOrderId` (common.j :15185),
    /// `GetOrderTargetUnit` (:15296) and `GetOrderPointX`/`GetOrderPointY` (:15203).
    pub order: i32,
    pub order_target: Option<u32>,
    pub order_point: Option<(f32, f32)>,
}

/// Mutable interpreter state, cloned per episode from the post-initialisation snapshot.
#[derive(Clone, Debug)]
pub struct VmState {
    pub globals: Vec<Slot>,
    pub handles: Vec<HandleObj>,
    pub units: Vec<VmUnit>,
    pub host_units: FxHashMap<u64, u32>,
    /// Hashtables: (table handle, parent key, child key) -> value.
    pub tables: FxHashMap<(u32, i32, i32), Value>,
    /// Reference counts of handle ids currently stored inside `tables`, turning [`Self::release`]'s
    /// hashtable-reference check from an `O(|tables|)` linear scan into `O(1)`.
    table_handle_refs: FxHashMap<u32, u32>,
    /// Child keys indexed by `(table_handle, parent_key)` -> `(store_table, child_key)`, turning
    /// `FlushChildHashtable` from an `O(|tables|)` linear scan into `O(|child_keys|)`.
    table_children: FxHashMap<(u32, i32), BTreeSet<(u32, i32)>>,
    /// Handle ids currently holding a [`HandleObj::Trigger`], in ascending handle order, turning
    /// [`Exec::player_unit_triggers`] from `O(|handles|)` into `O(|triggers|)`.
    pub(crate) trigger_handles: BTreeSet<u32>,
    /// Subset of `trigger_handles` with non-empty `unit_events`, turning [`Exec::unit_triggers`]
    /// from `O(|handles|)` into `O(|unit_event_triggers|)`.
    pub(crate) unit_event_triggers: BTreeSet<u32>,
    pub ctx: EventCtx,
    pub ops: u64,
    pub op_limit: u64,
    pub depth: u32,
    /// The script line of the statement executing (runtime-error cites).
    pub line: usize,
    /// The function executing (diagnostics).
    pub cur_fn: FnId,
    /// Freed handle slots, reused by [`VmState::alloc`] (the engine recycles handle ids too).
    pub free: Vec<u32>,
    /// Undo log of one speculative dispatch ([`VmState::begin`]); `None` outside one.
    pub journal: Option<Journal>,
    /// Game-clock seconds the VM last saw (timers are due against it).
    pub now: f64,
    /// Whether `TimerStart` arms timers. False while `main` runs: the map-wide timers started at
    /// initialisation are the rest of the map, which the spell layer does not run.
    pub timers_live: bool,
    /// Timers with a `due` time.
    pub armed: BTreeSet<u32>,
    pub timer_seq: u64,
    /// `SetPlayerAlliance(source, other, type, value)` writes: (source, other, type) -> value.
    pub alliances: FxHashMap<(i32, i32, i32), bool>,
    /// Host-scheduled work with a due time (delayed `UnitDamagePoint`): (due, seq, args).
    pub delayed: Vec<(f64, u64, Vec<Value>)>,
    /// FOUNDATION checkpoint 18: `DefineStartLocation(index, x, y)` writes from `config`.
    pub start_locs: BTreeMap<i32, (f32, f32)>,
    /// `SetPlayerStartLocation(player, index)` writes from `config`, by player index.
    pub player_starts: BTreeMap<i32, i32>,
    /// `SetPlayerController(player, controller)` writes from `config` (`:84125`-`:84134`), by
    /// player index. FOUNDATION checkpoint 24: kept on the state (rather than only in the
    /// initialisation host) because the stage body's damage meter (`b7F` :36289) asks a dispatch
    /// `GetPlayerController` on the damage source's owner.
    pub player_controllers: BTreeMap<i32, i32>,
    /// FOUNDATION checkpoint 33: the player-state store - `SetPlayerState`'s money counters, by
    /// (player index, `playerstate`) -> value. The engine keeps one such counter per player and
    /// state; a read answers the stored value and an unwritten one the type's zero (`GetPlayerState`
    /// of a state nothing wrote is 0, the way `LoadInteger` of an unsaved key is). Only the two the
    /// port can own are ever stored ([`crate::spell::PLAYER_STATE_RESOURCE_GOLD`] and
    /// [`crate::spell::PLAYER_STATE_RESOURCE_LUMBER`]); the episode presents its own purse for
    /// `Player(0)` before a dispatch and applies a write back.
    pub player_states: BTreeMap<(i32, i32), i32>,
    /// FOUNDATION checkpoint 35: the engine's per-player tech levels - `SetPlayerTechResearched`'s
    /// writes, by (player index, upgrade rawcode) -> level. `main`'s own difficulty block writes a
    /// player's starting techs here ([`Self::set_player_tech`] from the initialisation host), and a
    /// dispatch's writes are journaled like every other state; a read
    /// (`GetPlayerTechCount`/`GetPlayerTechResearched`) answers the stored level, and an upgrade
    /// nothing granted reads 0 - common.j's `GetPlayerTechCount`: "For an upgrade: returns player's
    /// upgrade level, or 0 if the player has not researched the upgrade at all." The episode presents
    /// its own researched levels for `Player(0)` before a dispatch and applies a write back.
    pub player_techs: BTreeMap<(i32, i32), i32>,
    /// FOUNDATION checkpoint 52: the script dummies walking a `move` order, by their index in
    /// [`Self::units`] - where the walk started, where it is going, how fast, and when the dummy was
    /// created (the timed life that bounds it). [`Self::advance_marches`] charges the straight line
    /// on the game clock, so a later `GetUnitX`/`GetUnitY`/`IsUnitInRangeLoc` reads the marching
    /// position. The engine's own pathing search is this answer's residual
    /// ([`crate::spell::Caps::dummy_march`]).
    pub marches: BTreeMap<u32, March>,
    /// Reusable undo buffer across [`Self::begin`] / [`Self::commit`] / [`Self::rollback`].
    undo_buf: Vec<Undo>,
    /// Reusable local-frame and argument-list pools across [`Exec::call`] and [`Exec::invoke`].
    pub(crate) frame_pool: Vec<Vec<Slot>>,
    pub(crate) arg_pool: Vec<Vec<Value>>,
}

/// FOUNDATION checkpoint 52: one walking script dummy ([`VmState::marches`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct March {
    pub from: (f32, f32),
    pub to: (f32, f32),
    /// Game units per second: the unit's `SetUnitMoveSpeed` write, else its type's `umvs`.
    pub speed: f64,
    /// The game time the walk started.
    pub start: f64,
}

impl March {
    /// The point the dummy stands at `now`, and whether it has arrived.
    pub fn at(&self, now: f64) -> ((f32, f32), bool) {
        let dx = f64::from(self.to.0 - self.from.0);
        let dy = f64::from(self.to.1 - self.from.1);
        let distance = dx.hypot(dy);
        let walked = (now - self.start).max(0.0) * self.speed;
        if distance <= 1e-9 || walked >= distance {
            return (self.to, true);
        }
        let t = walked / distance;
        ((self.from.0 + (dx * t) as f32, self.from.1 + (dy * t) as f32), false)
    }
}

/// Undo log: a dispatch that reaches an unmodelled native is rolled back, so a handler either
/// runs completely on modelled natives or leaves no trace (FOUNDATION checkpoint 16).
#[derive(Clone, Debug, Default)]
pub struct Journal {
    handles_len: usize,
    units_len: usize,
    timer_seq: u64,
    undo: Vec<Undo>,
}

#[derive(Clone, Debug)]
enum Undo {
    Scalar(u32, Value),
    Elem(u32, i32, Option<Value>),
    Handle(u32, HandleObj),
    Unit(u32, VmUnit),
    Table((u32, i32, i32), Option<Value>),
    HostUnit(u64),
    /// FOUNDATION checkpoint 33: a `SetPlayerState` write.
    PlayerState((i32, i32), Option<i32>),
    /// FOUNDATION checkpoint 35: a `SetPlayerTechResearched` write.
    PlayerTech((i32, i32), Option<i32>),
    FreePop(u32),
    FreePush,
    ArmedInsert(u32),
    ArmedRemove(u32),
    March(u32, Option<March>),
    DelayedPush,
    DelayedRemove(usize, (f64, u64, Vec<Value>)),
}

/// The world behind the VM.
pub trait Host {
    /// A native the core does not implement. `Err(VmError::Unsupported)` if not modelled.
    fn native(&mut self, ex: &mut Exec, st: &mut VmState, name: &str, args: &[Value]) -> Result<Value, VmError>;
}

/// `GetHandleId` values start at 0x100000 in the engine.
pub const HANDLE_BASE: i32 = 0x100000;

/// Player handles occupy handles 1..=28 (`Player(0)`..`Player(27)`).
pub const PLAYER_SLOTS: i32 = 28;

enum Flow {
    Next,
    Exit,
    Return(Value),
}

impl VmState {
    pub fn new(prog: &Program) -> VmState {
        let globals = prog
            .globals
            .iter()
            .map(|g| if g.array { Slot::Array(Box::new((FxHashMap::default(), g.ty.default()))) } else { Slot::Scalar(g.ty.default()) })
            .collect();
        let mut st = VmState {
            globals,
            handles: vec![HandleObj::Free],
            units: Vec::new(),
            host_units: FxHashMap::default(),
            tables: FxHashMap::default(),
            table_handle_refs: FxHashMap::default(),
            table_children: FxHashMap::default(),
            trigger_handles: BTreeSet::new(),
            unit_event_triggers: BTreeSet::new(),
            ctx: EventCtx::default(),
            ops: 0,
            op_limit: 200_000_000,
            depth: 0,
            line: 0,
            cur_fn: 0,
            free: Vec::new(),
            journal: None,
            now: 0.0,
            timers_live: false,
            armed: BTreeSet::new(),
            timer_seq: 0,
            alliances: FxHashMap::default(),
            delayed: Vec::new(),
            start_locs: BTreeMap::new(),
            player_starts: BTreeMap::new(),
            player_controllers: BTreeMap::new(),
            player_states: BTreeMap::new(),
            player_techs: BTreeMap::new(),
            marches: BTreeMap::new(),
            undo_buf: Vec::new(),
            frame_pool: Vec::new(),
            arg_pool: Vec::new(),
        };
        for p in 0..PLAYER_SLOTS {
            st.alloc(HandleObj::Player(p));
        }
        st
    }

    /// Start a speculative dispatch: every later write is logged until [`Self::commit`] or
    /// [`Self::rollback`].
    pub fn begin(&mut self) {
        let mut undo = std::mem::take(&mut self.undo_buf);
        undo.clear();
        self.journal = Some(Journal {
            handles_len: self.handles.len(),
            units_len: self.units.len(),
            timer_seq: self.timer_seq,
            undo,
        });
    }

    pub fn commit(&mut self) {
        if let Some(mut j) = self.journal.take() {
            j.undo.clear();
            self.undo_buf = j.undo;
        }
    }

    /// Undo every write since [`Self::begin`].
    pub fn rollback(&mut self) {
        let Some(mut j) = self.journal.take() else { return };
        for u in j.undo.drain(..).rev() {
            match u {
                Undo::Scalar(g, v) => self.globals[g as usize] = Slot::Scalar(v),
                Undo::Elem(g, i, v) => {
                    if let Slot::Array(arr) = &mut self.globals[g as usize] {
                        match v {
                            Some(v) => arr.0.insert(i, v),
                            None => arr.0.remove(&i),
                        };
                    }
                }
                Undo::Handle(h, obj) => {
                    let is_trig = matches!(&obj, HandleObj::Trigger(_));
                    let has_ue = matches!(&obj, HandleObj::Trigger(tr) if !tr.unit_events.is_empty());
                    if (h as usize) < self.handles.len() {
                        self.handles[h as usize] = obj;
                    }
                    if is_trig {
                        self.trigger_handles.insert(h);
                    } else {
                        self.trigger_handles.remove(&h);
                    }
                    if has_ue {
                        self.unit_event_triggers.insert(h);
                    } else {
                        self.unit_event_triggers.remove(&h);
                    }
                }
                Undo::Unit(u, view) => {
                    if (u as usize) < self.units.len() {
                        self.units[u as usize] = view;
                    }
                }
                Undo::Table(k, v) => {
                    self.apply_table_write(k, v);
                }
                Undo::PlayerState(k, v) => {
                    match v {
                        Some(v) => self.player_states.insert(k, v),
                        None => self.player_states.remove(&k),
                    };
                }
                Undo::PlayerTech(k, v) => {
                    match v {
                        Some(v) => self.player_techs.insert(k, v),
                        None => self.player_techs.remove(&k),
                    };
                }
                Undo::HostUnit(k) => {
                    self.host_units.remove(&k);
                }
                Undo::FreePop(h) => {
                    self.free.push(h);
                }
                Undo::FreePush => {
                    self.free.pop();
                }
                Undo::ArmedInsert(t) => {
                    self.armed.remove(&t);
                }
                Undo::ArmedRemove(t) => {
                    self.armed.insert(t);
                }
                Undo::March(u, prev) => {
                    match prev {
                        Some(m) => self.marches.insert(u, m),
                        None => self.marches.remove(&u),
                    };
                }
                Undo::DelayedPush => {
                    self.delayed.pop();
                }
                Undo::DelayedRemove(i, item) => {
                    if i <= self.delayed.len() {
                        self.delayed.insert(i, item);
                    }
                }
            }
        }
        let cut = j.handles_len as u32;
        let _ = self.trigger_handles.split_off(&cut);
        let _ = self.unit_event_triggers.split_off(&cut);
        self.handles.truncate(j.handles_len);
        self.units.truncate(j.units_len);
        self.timer_seq = j.timer_seq;
        self.undo_buf = j.undo;
    }

    pub fn arm_timer(&mut self, t: u32) {
        if self.armed.insert(t) {
            self.log(|_| Some(Undo::ArmedInsert(t)));
        }
    }

    pub fn disarm_timer(&mut self, t: u32) {
        if self.armed.remove(&t) {
            self.log(|_| Some(Undo::ArmedRemove(t)));
        }
    }

    pub fn insert_march(&mut self, u: u32, march: March) {
        let prev = self.marches.get(&u).copied();
        self.log(|_| Some(Undo::March(u, prev)));
        self.marches.insert(u, march);
    }

    pub fn push_delayed(&mut self, item: (f64, u64, Vec<Value>)) {
        self.log(|_| Some(Undo::DelayedPush));
        self.delayed.push(item);
    }

    pub fn remove_delayed(&mut self, i: usize) -> (f64, u64, Vec<Value>) {
        let item = self.delayed.remove(i);
        if let Some(j) = self.journal.as_mut() {
            j.undo.push(Undo::DelayedRemove(i, item.clone()));
        }
        item
    }

    pub fn register_unit_event(&mut self, t: u32, u: u32, event: i32) {
        let mut added = false;
        if let Some(HandleObj::Trigger(tr)) = self.handle_mut(t) {
            tr.unit_events.push((u, event));
            added = true;
        }
        if added {
            self.unit_event_triggers.insert(t);
        }
    }

    /// FOUNDATION checkpoint 52: charge every walking script dummy's straight line up to `now` -
    /// the engine's own move order, minus the pathing search (the answer's residual). A dummy that
    /// has arrived keeps the destination and stops walking; one whose index no longer names a live
    /// unit is dropped.
    pub fn advance_marches(&mut self, now: f64) {
        if self.marches.is_empty() {
            return;
        }
        let mut done: Vec<u32> = Vec::new();
        for (index, march) in self.marches.iter_mut() {
            let Some(unit) = self.units.get_mut(*index as usize) else {
                done.push(*index);
                continue;
            };
            if unit.removed || unit.dead {
                done.push(*index);
                continue;
            }
            let (at, arrived) = march.at(now);
            unit.x = at.0;
            unit.y = at.1;
            if arrived {
                done.push(*index);
            }
        }
        for index in done {
            self.marches.remove(&index);
        }
    }

    /// `IsPlayerAlly(p, q)`: `p` grants `q` `ALLIANCE_PASSIVE` (`ConvertAllianceType(0)`), the
    /// flag `SetPlayerAllianceStateAllyBJ` sets first; a player is always its own ally.
    pub fn is_ally(&self, p: i32, q: i32) -> bool {
        p == q || self.alliances.get(&(p, q, 0)).copied().unwrap_or(false)
    }

    /// The next armed timer due at or before `until`: (due, seq, handle).
    pub fn next_due(&self, until: f64) -> Option<(f64, u64, u32)> {
        self.armed
            .iter()
            .filter_map(|h| match self.handles.get(*h as usize) {
                Some(HandleObj::Timer(t)) => t.due.map(|d| (d, t.seq, *h)),
                _ => None,
            })
            .filter(|(d, _, _)| *d <= until + 1e-9)
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
    }

    fn log(&mut self, f: impl FnOnce(&Self) -> Option<Undo>) {
        if self.journal.is_some() {
            if let Some(u) = f(self) {
                if let Some(j) = self.journal.as_mut() {
                    j.undo.push(u);
                }
            }
        }
    }

    /// Log a global write (scalar, or element `i` of an array) before it happens.
    pub fn note_global(&mut self, g: u32, i: Option<i32>) {
        self.log(|st| match (&st.globals[g as usize], i) {
            (Slot::Scalar(v), _) => Some(Undo::Scalar(g, v.clone())),
            (Slot::Array(arr), Some(i)) => Some(Undo::Elem(g, i, arr.0.get(&i).cloned())),
            _ => None,
        });
    }

    /// Mutable handle access that logs the old object.
    pub fn handle_mut(&mut self, h: u32) -> Option<&mut HandleObj> {
        let pre = self.journal.as_ref().map(|j| (h as usize) < j.handles_len).unwrap_or(false);
        if pre {
            self.log(|st| st.handles.get(h as usize).map(|o| Undo::Handle(h, o.clone())));
        }
        self.handles.get_mut(h as usize)
    }

    /// FOUNDATION checkpoint 33: one `SetPlayerState` write, journaled like a hashtable insert so a
    /// dispatch that later rolls back leaves the purse as it was.
    pub fn set_player_state(&mut self, player: i32, state: i32, value: i32) {
        let k = (player, state);
        self.log(|st| Some(Undo::PlayerState(k, st.player_states.get(&k).copied())));
        self.player_states.insert(k, value);
    }

    /// The store's value, or the type's zero for a counter nothing wrote.
    pub fn player_state(&self, player: i32, state: i32) -> i32 {
        self.player_states.get(&(player, state)).copied().unwrap_or(0)
    }

    /// FOUNDATION checkpoint 35: a `SetPlayerTechResearched` write, journaled so a rolled-back
    /// dispatch leaves the player's tech table as it found it.
    pub fn set_player_tech(&mut self, player: i32, upgrade: i32, level: i32) {
        let k = (player, upgrade);
        self.log(|st| Some(Undo::PlayerTech(k, st.player_techs.get(&k).copied())));
        self.player_techs.insert(k, level);
    }

    /// The player's level in an upgrade, or 0 for one nothing granted (common.j :19703).
    pub fn player_tech(&self, player: i32, upgrade: i32) -> i32 {
        self.player_techs.get(&(player, upgrade)).copied().unwrap_or(0)
    }

    fn apply_table_write(&mut self, k: (u32, i32, i32), v: Option<Value>) {
        let parent_bucket = (k.0 & TABLE_HANDLE_MASK, k.1);
        let child_entry = (k.0, k.2);
        let old = match v {
            Some(new_v) => {
                if let Some(nh) = new_v.handle() {
                    *self.table_handle_refs.entry(nh).or_insert(0) += 1;
                }
                self.table_children
                    .entry(parent_bucket)
                    .or_default()
                    .insert(child_entry);
                self.tables.insert(k, new_v)
            }
            None => {
                let removed = self.tables.remove(&k);
                if removed.is_some() {
                    let empty = if let Some(children) = self.table_children.get_mut(&parent_bucket) {
                        children.remove(&child_entry);
                        children.is_empty()
                    } else {
                        false
                    };
                    if empty {
                        self.table_children.remove(&parent_bucket);
                    }
                }
                removed
            }
        };
        if let Some(oh) = old.as_ref().and_then(Value::handle) {
            let zero = if let Some(cnt) = self.table_handle_refs.get_mut(&oh) {
                *cnt = cnt.saturating_sub(1);
                *cnt == 0
            } else {
                false
            };
            if zero {
                self.table_handle_refs.remove(&oh);
            }
        }
    }

    pub fn table_insert(&mut self, k: (u32, i32, i32), v: Value) {
        self.log(|st| Some(Undo::Table(k, st.tables.get(&k).cloned())));
        self.apply_table_write(k, Some(v));
    }

    pub fn table_remove(&mut self, k: (u32, i32, i32)) {
        if !self.tables.contains_key(&k) {
            return;
        }
        self.log(|st| Some(Undo::Table(k, st.tables.get(&k).cloned())));
        self.apply_table_write(k, None);
    }

    pub fn flush_child_hashtable(&mut self, t: u32, p: i32) {
        let Some(children) = self.table_children.get(&(t, p)).cloned() else {
            return;
        };
        for (store_table, child) in children {
            self.table_remove((store_table, p, child));
        }
    }

    pub fn table_retain(&mut self, keep: impl Fn(&(u32, i32, i32)) -> bool) {
        let gone: Vec<(u32, i32, i32)> = self.tables.keys().filter(|k| !keep(k)).copied().collect();
        for k in gone {
            self.table_remove(k);
        }
    }

    pub fn alloc(&mut self, obj: HandleObj) -> u32 {
        let is_trig = matches!(&obj, HandleObj::Trigger(_));
        let has_ue = matches!(&obj, HandleObj::Trigger(tr) if !tr.unit_events.is_empty());
        let h = if let Some(h) = self.free.pop() {
            self.log(|_| Some(Undo::FreePop(h)));
            if let Some(slot) = self.handle_mut(h) {
                *slot = obj;
            }
            h
        } else {
            self.handles.push(obj);
            (self.handles.len() - 1) as u32
        };
        if is_trig {
            self.trigger_handles.insert(h);
        } else {
            self.trigger_handles.remove(&h);
        }
        if has_ue {
            self.unit_event_triggers.insert(h);
        } else {
            self.unit_event_triggers.remove(&h);
        }
        h
    }

    /// Free a handle slot (`RemoveLocation`, `DestroyGroup`, ...).
    pub fn release(&mut self, h: u32) {
        if matches!(self.handles.get(h as usize), Some(HandleObj::Free | HandleObj::Player(_)) | None) {
            return;
        }
        if let Some(slot) = self.handle_mut(h) {
            *slot = HandleObj::Free;
            self.trigger_handles.remove(&h);
            self.unit_event_triggers.remove(&h);
            // The engine recycles a handle id only once nothing references it; a hashtable entry
            // holds a reference, so a destroyed object still saved in one keeps its id (a later
            // `Load*Handle` sees the dead object, not an unrelated new one). Ids referenced from
            // a hashtable at release time are therefore not reused.
            if !self.table_handle_refs.contains_key(&h) {
                self.log(|_| Some(Undo::FreePush));
                self.free.push(h);
            }
        }
    }

    pub fn player(&self, index: i32) -> Value {
        if (0..PLAYER_SLOTS).contains(&index) {
            Value::Handle(1 + index as u32)
        } else {
            Value::Null
        }
    }

    pub fn player_index(&self, v: &Value) -> Option<i32> {
        match v.handle().and_then(|h| self.handles.get(h as usize)) {
            Some(HandleObj::Player(p)) => Some(*p),
            _ => None,
        }
    }

    pub fn global(&self, prog: &Program, name: &str) -> Option<Value> {
        match &self.globals[*prog.global_index.get(name)? as usize] {
            Slot::Scalar(v) => Some(v.clone()),
            Slot::Array(..) => None,
        }
    }

    pub fn set_global(&mut self, prog: &Program, name: &str, v: Value) {
        if let Some(&g) = prog.global_index.get(name) {
            self.note_global(g, None);
            self.globals[g as usize] = Slot::Scalar(v);
        }
    }

    pub fn global_elem(&self, prog: &Program, name: &str, idx: i32) -> Option<Value> {
        match &self.globals[*prog.global_index.get(name)? as usize] {
            Slot::Array(arr) => Some(arr.0.get(&idx).cloned().unwrap_or_else(|| arr.1.clone())),
            Slot::Scalar(_) => None,
        }
    }

    /// Write one element of a global array (`set cO[slot]=…`), journaled exactly like
    /// [`Self::set_global`]: a dispatch that rolls back leaves the element as it was.
    ///
    /// FOUNDATION checkpoint 44: the hero-group seed ([`crate::spell::SpellLayer::seed_hero_group`])
    /// writes `gv[0]` (the slot `xWo` allocates on the unit's first entry) and the group itself
    /// through the handle journal. Nothing in a handler body reaches this method: the script writes
    /// its own arrays through `Expr::Index`, which the interpreter already journals.
    pub fn set_global_elem(&mut self, prog: &Program, name: &str, idx: i32, v: Value) {
        if let Some(&g) = prog.global_index.get(name) {
            self.note_global(g, Some(idx));
            if let Slot::Array(arr) = &mut self.globals[g as usize] {
                arr.0.insert(idx, v);
            }
        }
    }

    /// `GroupAddUnit`'s own effect, for a caller outside the interpreter: add `unit` to the group
    /// `group` when it is not already a member (`common.j` :18938 answers false for a duplicate, so
    /// the engine holds one copy of a handle). Journaled through [`Self::handle_mut`], so a
    /// rolled-back dispatch restores the group's membership with everything else.
    pub fn group_add_unit(&mut self, group: &Value, unit: &Value) -> bool {
        let (Some(g), Some(u)) = (group.handle(), unit.handle()) else { return false };
        let mut added = false;
        if let Some(HandleObj::Group(v)) = self.handle_mut(g) {
            if !v.contains(&u) {
                v.push(u);
                added = true;
            }
        }
        added
    }

    /// The handles a group holds, in the engine's enumeration order (the order they were added).
    pub fn group_units(&self, group: &Value) -> Option<&[u32]> {
        match self.handles.get(group.handle()? as usize) {
            Some(HandleObj::Group(v)) => Some(v),
            _ => None,
        }
    }

    /// Intern a host-backed unit: the same key always maps to the same handle. `refresh`
    /// overwrites the cached record with the host's current view.
    pub fn host_unit(&mut self, key: u64, mut view: VmUnit) -> Value {
        view.host_key = Some(key);
        if let Some(&h) = self.host_units.get(&key) {
            if let HandleObj::Unit(u) = self.handles[h as usize] {
                if self.units[u as usize] != view {
                    self.note_unit(u);
                    self.units[u as usize] = view;
                }
            }
            return Value::Handle(h);
        }
        self.units.push(view);
        let h = self.alloc(HandleObj::Unit((self.units.len() - 1) as u32));
        self.log(|_| Some(Undo::HostUnit(key)));
        self.host_units.insert(key, h);
        Value::Handle(h)
    }

    pub fn new_unit(&mut self, mut u: VmUnit) -> Value {
        u.born = self.now;
        self.units.push(u);
        let h = self.alloc(HandleObj::Unit((self.units.len() - 1) as u32));
        Value::Handle(h)
    }

    pub fn unit(&self, v: &Value) -> Option<&VmUnit> {
        match v.handle().and_then(|h| self.handles.get(h as usize)) {
            Some(HandleObj::Unit(u)) => self.units.get(*u as usize),
            _ => None,
        }
    }

    fn note_unit(&mut self, u: u32) {
        let pre = self.journal.as_ref().map(|j| (u as usize) < j.units_len).unwrap_or(false);
        if pre {
            self.log(|st| st.units.get(u as usize).map(|x| Undo::Unit(u, x.clone())));
        }
    }

    pub fn unit_mut(&mut self, v: &Value) -> Option<&mut VmUnit> {
        let u = match v.handle().and_then(|h| self.handles.get(h as usize)) {
            Some(HandleObj::Unit(u)) => *u,
            _ => return None,
        };
        self.note_unit(u);
        self.units.get_mut(u as usize)
    }

    pub fn location(&self, v: &Value) -> Option<(f32, f32)> {
        match v.handle().and_then(|h| self.handles.get(h as usize)) {
            Some(HandleObj::Location(x, y)) => Some((*x, *y)),
            _ => None,
        }
    }

    pub fn rt(&self, msg: impl Into<String>) -> VmError {
        VmError::Runtime { line: self.line, msg: msg.into() }
    }
}

fn arith(op: Op, a: &Value, b: &Value) -> Result<Value, String> {
    use Value::*;
    Ok(match (a, b) {
        (Int(x), Int(y)) => match op {
            Op::Add => Int(x.wrapping_add(*y)),
            Op::Sub => Int(x.wrapping_sub(*y)),
            Op::Mul => Int(x.wrapping_mul(*y)),
            Op::Div => {
                if *y == 0 {
                    return Err("integer division by zero".into());
                }
                Int(x.wrapping_div(*y))
            }
            _ => unreachable!(),
        },
        (Int(_) | Real(_), Int(_) | Real(_)) => {
            let (x, y) = (a.real(), b.real());
            Real(match op {
                Op::Add => x + y,
                Op::Sub => x - y,
                Op::Mul => x * y,
                Op::Div => {
                    if y == 0.0 {
                        return Err("real division by zero".into());
                    }
                    x / y
                }
                _ => unreachable!(),
            })
        }
        (Str(_) | Null, Str(_) | Null) if op == Op::Add => Str(Arc::from(format!("{}{}", a.string(), b.string()).as_str())),
        _ => return Err(format!("bad operands {a:?} {op:?} {b:?}")),
    })
}

fn equal(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Int(x), Value::Int(y)) => x == y,
        (Value::Int(_) | Value::Real(_), Value::Int(_) | Value::Real(_)) => a.real() == b.real(),
        _ => a == b,
    }
}

/// Executes against a program and a host.
pub struct Exec<'p> {
    pub prog: &'p Program,
}

impl Exec<'_> {
    /// One native by name, with values the caller already holds - the entry point for a caller
    /// outside a handler body (the checkpoint tests drive `ForGroup` over a group the layer seeded,
    /// and `hft` over the presented world, this way). It is the same dispatch every interpreted
    /// call goes through: the core natives first, then the host's (`GroupAddUnit`, `ForGroup`,
    /// `GroupEnumUnitsInRangeOfLoc` are core natives; the world ones fall through to `Host`).
    pub fn run_native(&mut self, host: &mut dyn Host, st: &mut VmState, name: &str, args: Vec<Value>) -> Result<Value, VmError> {
        self.native_kind(host, st, CoreNative::classify(name), name, &args)
    }

    pub fn call(&mut self, host: &mut dyn Host, st: &mut VmState, f: FnId, args: Vec<Value>) -> Result<Value, VmError> {
        self.call_slice(host, st, f, &args)
    }

    pub fn call_slice(&mut self, host: &mut dyn Host, st: &mut VmState, f: FnId, args: &[Value]) -> Result<Value, VmError> {
        let func = &self.prog.funcs[f as usize];
        if st.depth > 400 {
            return Err(st.rt("call depth"));
        }
        let mut frame = st.frame_pool.pop().unwrap_or_default();
        frame.clone_from(&func.default_frame);
        for (i, a) in args.iter().enumerate() {
            if let Some(ty) = func.params.get(i) {
                frame[i] = Slot::Scalar(ty.coerce(a.clone()));
            }
        }
        st.depth += 1;
        let caller = std::mem::replace(&mut st.cur_fn, f);
        let r = self.block(host, st, &mut frame, &func.body);
        if r.is_ok() {
            st.cur_fn = caller;
        }
        st.depth -= 1;
        st.frame_pool.push(frame);
        match r? {
            Flow::Return(v) => Ok(match func.returns {
                Some(ty) => ty.coerce(v),
                None => Value::Null,
            }),
            _ => Ok(func.returns.map(|t| t.default()).unwrap_or(Value::Null)),
        }
    }

    fn tick(st: &mut VmState) -> Result<(), VmError> {
        st.ops += 1;
        if st.ops > st.op_limit {
            return Err(VmError::OpLimit);
        }
        Ok(())
    }

    fn block(&mut self, host: &mut dyn Host, st: &mut VmState, frame: &mut Vec<Slot>, body: &[Stmt]) -> Result<Flow, VmError> {
        for s in body {
            Self::tick(st)?;
            match s {
                Stmt::Set(var, idx, e, ty, line) => {
                    st.line = *line;
                    let v = ty.coerce(self.eval(host, st, frame, e)?);
                    let i = match idx {
                        Some(x) => Some(self.eval(host, st, frame, x)?.int()),
                        None => None,
                    };
                    let slot = match var {
                        Var::Local(l) => &mut frame[*l as usize],
                        Var::Global(g) => {
                            st.note_global(*g, i);
                            &mut st.globals[*g as usize]
                        }
                    };
                    match (slot, i) {
                        (Slot::Scalar(s), None) => *s = v,
                        (Slot::Array(arr), Some(i)) => {
                            arr.0.insert(i, v);
                        }
                        _ => return Err(st.rt("array/scalar mismatch")),
                    }
                }
                Stmt::Call(c, args, line) => {
                    st.line = *line;
                    self.invoke(host, st, frame, *c, args)?;
                }
                Stmt::If(arms, els, line) => {
                    st.line = *line;
                    let mut taken: &[Stmt] = els;
                    for (cond, body) in arms {
                        if self.eval(host, st, frame, cond)?.truthy() {
                            taken = body;
                            break;
                        }
                    }
                    match self.block(host, st, frame, taken)? {
                        Flow::Next => {}
                        f => return Ok(f),
                    }
                }
                Stmt::Loop(body, _) => loop {
                    Self::tick(st)?;
                    match self.block(host, st, frame, body)? {
                        Flow::Next => {}
                        Flow::Exit => break,
                        f => return Ok(f),
                    }
                },
                Stmt::ExitWhen(e, line) => {
                    st.line = *line;
                    if self.eval(host, st, frame, e)?.truthy() {
                        return Ok(Flow::Exit);
                    }
                }
                Stmt::Return(e, line) => {
                    st.line = *line;
                    let v = match e {
                        Some(e) => self.eval(host, st, frame, e)?,
                        None => Value::Null,
                    };
                    return Ok(Flow::Return(v));
                }
            }
        }
        Ok(Flow::Next)
    }

    fn invoke(&mut self, host: &mut dyn Host, st: &mut VmState, frame: &mut Vec<Slot>, c: Callee, args: &[Expr]) -> Result<Value, VmError> {
        let mut vals = st.arg_pool.pop().unwrap_or_default();
        vals.clear();
        for a in args {
            match self.eval(host, st, frame, a) {
                Ok(v) => vals.push(v),
                Err(e) => {
                    st.arg_pool.push(vals);
                    return Err(e);
                }
            }
        }
        let res = match c {
            Callee::Func(f) => self.call_slice(host, st, f, &vals),
            Callee::Native(n) => {
                let idx = n as usize;
                let prog = self.prog;
                self.native_kind(host, st, prog.core_natives[idx], &prog.natives[idx], &vals)
            }
        };
        st.arg_pool.push(vals);
        res
    }

    /// Evaluate one expression outside any function (global initialisers).
    pub fn eval_top(&mut self, host: &mut dyn Host, st: &mut VmState, e: &Expr) -> Result<Value, VmError> {
        let mut frame = Vec::new();
        self.eval(host, st, &mut frame, e)
    }

    fn eval(&mut self, host: &mut dyn Host, st: &mut VmState, frame: &mut Vec<Slot>, e: &Expr) -> Result<Value, VmError> {
        Ok(match e {
            Expr::Lit(v) => v.clone(),
            Expr::Var(v) => match v {
                Var::Local(l) => match &frame[*l as usize] {
                    Slot::Scalar(x) => x.clone(),
                    Slot::Array(..) => return Err(st.rt("array read as scalar")),
                },
                Var::Global(g) => match &st.globals[*g as usize] {
                    Slot::Scalar(x) => x.clone(),
                    Slot::Array(..) => return Err(st.rt("array read as scalar")),
                },
            },
            Expr::Index(v, i) => {
                let i = self.eval(host, st, frame, i)?.int();
                let slot = match v {
                    Var::Local(l) => &frame[*l as usize],
                    Var::Global(g) => &st.globals[*g as usize],
                };
                match slot {
                    Slot::Array(arr) => arr.0.get(&i).cloned().unwrap_or_else(|| arr.1.clone()),
                    Slot::Scalar(_) => return Err(st.rt("scalar indexed")),
                }
            }
            Expr::Call(c, args) => self.invoke(host, st, frame, *c, args)?,
            Expr::Code(f) => Value::Code(*f),
            Expr::Not(x) => Value::Bool(!self.eval(host, st, frame, x)?.truthy()),
            Expr::Neg(x) => match self.eval(host, st, frame, x)? {
                Value::Int(i) => Value::Int(i.wrapping_neg()),
                Value::Real(r) => Value::Real(-r),
                v => return Err(st.rt(format!("negate {v:?}"))),
            },
            Expr::Bin(Op::And, a, b) => {
                let l = self.eval(host, st, frame, a)?.truthy();
                Value::Bool(l && self.eval(host, st, frame, b)?.truthy())
            }
            Expr::Bin(Op::Or, a, b) => {
                let l = self.eval(host, st, frame, a)?.truthy();
                Value::Bool(l || self.eval(host, st, frame, b)?.truthy())
            }
            Expr::Bin(op, a, b) => {
                let l = self.eval(host, st, frame, a)?;
                let r = self.eval(host, st, frame, b)?;
                match op {
                    Op::Eq => Value::Bool(equal(&l, &r)),
                    Op::Ne => Value::Bool(!equal(&l, &r)),
                    Op::Lt | Op::Gt | Op::Le | Op::Ge => {
                        let (x, y) = match (&l, &r) {
                            (Value::Int(x), Value::Int(y)) => (*x as f64, *y as f64),
                            _ => (l.real() as f64, r.real() as f64),
                        };
                        Value::Bool(match op {
                            Op::Lt => x < y,
                            Op::Gt => x > y,
                            Op::Le => x <= y,
                            _ => x >= y,
                        })
                    }
                    _ => arith(*op, &l, &r).map_err(|m| st.rt(m))?,
                }
            }
        })
    }
}

impl Exec<'_> {
    /// Evaluate a boolexpr handle (trigger conditions and group filters).
    pub fn eval_boolexpr(&mut self, host: &mut dyn Host, st: &mut VmState, h: &Value) -> Result<bool, VmError> {
        let Some(id) = h.handle() else { return Ok(true) };
        let be = match st.handles.get(id as usize) {
            Some(HandleObj::BoolExpr(b)) => b.clone(),
            _ => return Err(st.rt("not a boolexpr")),
        };
        Ok(match be {
            BoolExpr::Func(f) => self.call_slice(host, st, f, &[])?.truthy(),
            BoolExpr::And(a, b) => self.eval_boolexpr(host, st, &Value::Handle(a))? && self.eval_boolexpr(host, st, &Value::Handle(b))?,
            BoolExpr::Or(a, b) => self.eval_boolexpr(host, st, &Value::Handle(a))? || self.eval_boolexpr(host, st, &Value::Handle(b))?,
            BoolExpr::Not(a) => !self.eval_boolexpr(host, st, &Value::Handle(a))?,
        })
    }

    /// `TriggerEvaluate`: the conditions in order; false at the first that fails.
    pub fn trigger_evaluate(&mut self, host: &mut dyn Host, st: &mut VmState, t: u32) -> Result<bool, VmError> {
        let conds = match st.handles.get(t as usize) {
            Some(HandleObj::Trigger(tr)) => tr.conditions.clone(),
            _ => return Ok(false),
        };
        let saved = st.ctx.triggering_trigger.replace(t);
        let mut ok = true;
        for c in conds {
            if !self.eval_boolexpr(host, st, &c)? {
                ok = false;
                break;
            }
        }
        st.ctx.triggering_trigger = saved;
        Ok(ok)
    }

    /// `TriggerExecute`: the actions in order.
    pub fn trigger_execute(&mut self, host: &mut dyn Host, st: &mut VmState, t: u32) -> Result<(), VmError> {
        let acts = match st.handles.get(t as usize) {
            Some(HandleObj::Trigger(tr)) => tr.actions.clone(),
            _ => return Ok(()),
        };
        let saved = st.ctx.triggering_trigger.replace(t);
        for a in acts {
            self.call_slice(host, st, a, &[])?;
        }
        st.ctx.triggering_trigger = saved;
        Ok(())
    }

    /// Triggers registered for a player-unit `event` on `player`, in registration order.
    pub fn player_unit_triggers(st: &VmState, event: i32, player: i32) -> Vec<u32> {
        st.trigger_handles
            .iter()
            .copied()
            .filter(|&i| match st.handles.get(i as usize) {
                Some(HandleObj::Trigger(t)) => t.enabled && t.player_unit_events.iter().any(|e| e.0 == event && (e.1 == player || e.1 == -1)),
                _ => false,
            })
            .collect()
    }

    /// Fire a player-unit event: each registered trigger evaluates its conditions, then runs its
    /// actions, with `ctx` as the event context (the engine's trigger dispatch).
    pub fn fire_player_unit_event(&mut self, host: &mut dyn Host, st: &mut VmState, event: i32, player: i32, ctx: EventCtx) -> Result<u32, VmError> {
        let triggers = Self::player_unit_triggers(st, event, player);
        self.fire_triggers(host, st, &triggers, event, player, ctx)
    }

    /// [`Self::fire_player_unit_event`] over an already-resolved trigger list.
    pub fn fire_triggers(&mut self, host: &mut dyn Host, st: &mut VmState, triggers: &[u32], event: i32, player: i32, ctx: EventCtx) -> Result<u32, VmError> {
        let mut fired = 0;
        for &t in triggers {
            let saved = std::mem::replace(&mut st.ctx, ctx.clone());
            st.ctx.event_id = event;
            st.ctx.trigger_player = Some(player);
            let r = self.trigger_evaluate(host, st, t).and_then(|ok| if ok { self.trigger_execute(host, st, t) } else { Ok(()) });
            st.ctx = saved;
            r?;
            fired += 1;
        }
        Ok(fired)
    }

    /// Triggers registered for a unit `event` on `unit` (a unit handle), in registration order
    /// (`TriggerRegisterUnitEvent`, common.j :15715): the unit-event half of
    /// [`Self::player_unit_triggers`]. FOUNDATION checkpoint 22.
    pub fn unit_triggers(st: &VmState, unit: u32, event: i32) -> Vec<u32> {
        st.unit_event_triggers
            .iter()
            .copied()
            .filter(|&i| match st.handles.get(i as usize) {
                Some(HandleObj::Trigger(t)) => t.enabled && t.unit_events.iter().any(|e| e.0 == unit && e.1 == event),
                _ => false,
            })
            .collect()
    }

    /// Fire a unit event (`EVENT_UNIT_DAMAGED`, `EVENT_UNIT_ISSUED_ORDER`, ...) for `unit` (a unit
    /// handle): each trigger registered on that unit for the event evaluates its conditions, then
    /// runs its actions, with `ctx` as the event data. `GetTriggerPlayer` is null here: jassdoc and
    /// common.j document the getter for player-unit events, and the port does not claim an answer
    /// for a unit event. FOUNDATION checkpoint 22.
    pub fn fire_unit_event(&mut self, host: &mut dyn Host, st: &mut VmState, unit: u32, event: i32, ctx: EventCtx) -> Result<u32, VmError> {
        let triggers = Self::unit_triggers(st, unit, event);
        self.fire_triggers(host, st, &triggers, event, -1, ctx)
    }

    /// Fire one due timer (the earliest at or before `until`; ties in start order): advance the
    /// clock to its expiry, re-arm a periodic timer, then run its callback with `GetExpiredTimer`.
    /// Returns the handle fired, `None` when nothing is due.
    pub fn fire_next_timer(&mut self, host: &mut dyn Host, st: &mut VmState, until: f64) -> Result<Option<u32>, VmError> {
        let Some((due, _, t)) = st.next_due(until) else { return Ok(None) };
        st.now = st.now.max(due);
        let mut func = None;
        let mut rearm = false;
        st.timer_seq += 1;
        let seq = st.timer_seq;
        if let Some(HandleObj::Timer(tm)) = st.handle_mut(t) {
            func = tm.func;
            if tm.periodic && tm.timeout > 0.0 {
                tm.due = Some(due + f64::from(tm.timeout));
                tm.seq = seq;
                rearm = true;
            } else {
                tm.due = None;
            }
        }
        if !rearm {
            st.disarm_timer(t);
        }
        if let Some(f) = func {
            let saved = std::mem::take(&mut st.ctx);
            st.ctx.expired_timer = Some(t);
            let r = self.call_slice(host, st, f, &[]);
            st.ctx = saved;
            r?;
        }
        Ok(Some(t))
    }

    /// The `GroupEnum*` filter step: clear `group`, then add each candidate the filter admits,
    /// in the host's enumeration order.
    pub fn group_enum(&mut self, host: &mut dyn Host, st: &mut VmState, group: &Value, candidates: Vec<u32>, filter: &Value) -> Result<(), VmError> {
        let Some(g) = group.handle() else { return Ok(()) };
        if let Some(HandleObj::Group(v)) = st.handle_mut(g) {
            v.clear();
        }
        for u in candidates {
            let saved = st.ctx.filter_unit.replace(u);
            let ok = if filter.handle().is_some() { self.eval_boolexpr(host, st, filter) } else { Ok(true) };
            st.ctx.filter_unit = saved;
            if ok? {
                if let Some(HandleObj::Group(v)) = st.handle_mut(g) {
                    v.push(u);
                }
            }
        }
        Ok(())
    }

    fn native_kind(&mut self, host: &mut dyn Host, st: &mut VmState, kind: CoreNative, name: &str, a: &[Value]) -> Result<Value, VmError> {
        let r = |i: usize| a.get(i).map(|v| v.real()).unwrap_or(0.0);
        let n = |i: usize| a.get(i).map(|v| v.int()).unwrap_or(0);
        let h = |i: usize| a.get(i).and_then(|v| v.handle());
        let s = |i: usize| a.get(i).map(|v| v.string()).unwrap_or_default();
        Ok(match kind {
            // Conversions and math (common.j).
            CoreNative::I2R => Value::Real(n(0) as f32),
            CoreNative::R2I => Value::Int(r(0) as i32),
            CoreNative::I2S => Value::Str(Arc::from(n(0).to_string().as_str())),
            CoreNative::R2S => Value::Str(Arc::from(format!("{:.3}", r(0)).as_str())),
            CoreNative::S2I => Value::Int(s(0).trim().parse::<i32>().unwrap_or(0)),
            CoreNative::S2R => Value::Real(s(0).trim().parse::<f32>().unwrap_or(0.0)),
            CoreNative::StringLength => Value::Int(s(0).chars().count() as i32),
            CoreNative::SubString => {
                let c: Vec<char> = s(0).chars().collect();
                let (b, e) = (n(1).max(0) as usize, (n(2).max(0) as usize).min(c.len()));
                Value::Str(Arc::from(if b < e { c[b..e].iter().collect::<String>() } else { String::new() }.as_str()))
            }
            CoreNative::Sin => Value::Real(r(0).sin()),
            CoreNative::Cos => Value::Real(r(0).cos()),
            CoreNative::Tan => Value::Real(r(0).tan()),
            CoreNative::Asin => Value::Real(r(0).asin()),
            CoreNative::Acos => Value::Real(r(0).acos()),
            CoreNative::Atan => Value::Real(r(0).atan()),
            CoreNative::Atan2 => Value::Real(r(0).atan2(r(1))),
            CoreNative::SquareRoot => Value::Real(if r(0) <= 0.0 { 0.0 } else { r(0).sqrt() }),
            CoreNative::Pow => Value::Real(r(0).powf(r(1))),

            // common.j `MathRound` (patch 1.32): the nearest integer, and an exact half rounds
            // **away from zero** - `R2I(r + 0.5)` for r > 0 and `R2I(r - 0.5)` for r < 0, the
            // rounding idiom the script itself and the community's `Round` libraries use (Hive
            // "Small Code Snippets" thread 40758 p.17; wc3sear.ch "Round": `Round(1.5) == 2`).
            // The engine's own tie is still not directly evidenced; checkpoint 18 left the native
            // refusing a tie for that reason. Checkpoint 28 answers it because of where this map's
            // values can go: all six `MathRound` call sites (`:16100`, `:16137`, `:32443`,
            // `:35799`, `:53855`, `:74159`) compute `K*255*0.01`, clamp it to 0..255 and pass it as
            // the **alpha** of `SetUnitVertexColor`, a presentation write nothing reads back - so
            // neither reading of a tie can move a simulated number
            // (`tests::the_math_round_sites_feed_only_the_vertex_colour` pins all six).
            CoreNative::MathRound => Value::Int(r(0).round() as i32),
            CoreNative::Deg2Rad => Value::Real(r(0).to_radians()),
            CoreNative::Rad2Deg => Value::Real(r(0).to_degrees()),
            CoreNative::Convert => Value::Enum(n(0)),
            CoreNative::GetHandleId => match a.first() {
                Some(Value::Handle(x)) => Value::Int(HANDLE_BASE + *x as i32),
                Some(Value::Enum(x)) => Value::Int(*x),
                _ => Value::Int(0),
            },
            // Player-slot constants. jassdoc common.j: "only affected by WorldEditor version (>=6060)
            // specified in the map's war3map.w3i"; this map's w3i (format 25) stores editor version 0,
            // so the classic values hold: 12 players, victim 13, extra 14, 16 slots, passive 15,
            // aggressive 12.
            CoreNative::GetBJMaxPlayers => Value::Int(12),
            CoreNative::GetBJPlayerNeutralVictim => Value::Int(13),
            CoreNative::GetBJPlayerNeutralExtra => Value::Int(14),
            CoreNative::GetBJMaxPlayerSlots => Value::Int(16),
            CoreNative::GetPlayerNeutralPassive => Value::Int(15),
            CoreNative::GetPlayerNeutralAggressive => Value::Int(12),
            CoreNative::Player => st.player(n(0)),
            CoreNative::GetPlayerId => Value::Int(a.first().and_then(|p| st.player_index(p)).unwrap_or(-1)),
            // Locations and rects.
            CoreNative::Location => Value::Handle(st.alloc(HandleObj::Location(r(0), r(1)))),
            CoreNative::GetLocationX | CoreNative::GetLocationY => match a.first().and_then(|v| st.location(v)) {
                Some((x, y)) => Value::Real(if matches!(kind, CoreNative::GetLocationX) { x } else { y }),
                // FOUNDATION checkpoint 33: a null location reads as the map origin.
                None if matches!(a.first(), Some(Value::Null) | None) => Value::Real(0.0),
                None => return Err(st.rt("GetLocation of a non-location")),
            },
            CoreNative::RemoveLocationOrRect => {
                if let Some(x) = h(0) {
                    st.release(x);
                }
                Value::Null
            }
            CoreNative::Rect => Value::Handle(st.alloc(HandleObj::Rect(r(0), r(1), r(2), r(3)))),
            CoreNative::GetRectCenterX
            | CoreNative::GetRectCenterY
            | CoreNative::GetRectMinX
            | CoreNative::GetRectMinY
            | CoreNative::GetRectMaxX
            | CoreNative::GetRectMaxY => {
                match h(0).and_then(|x| st.handles.get(x as usize)) {
                    Some(HandleObj::Rect(x0, y0, x1, y1)) => Value::Real(match kind {
                        CoreNative::GetRectCenterX => (x0 + x1) / 2.0,
                        CoreNative::GetRectCenterY => (y0 + y1) / 2.0,
                        CoreNative::GetRectMinX => *x0,
                        CoreNative::GetRectMinY => *y0,
                        CoreNative::GetRectMaxX => *x1,
                        _ => *y1,
                    }),
                    // As for locations: a still-unset global rect is unmodelled, not a fault.
                    _ if matches!(a.first(), Some(Value::Null) | None) => {
                        return Err(VmError::Unsupported("rect read of null".to_owned()))
                    }
                    _ => return Err(st.rt("rect read of a non-rect")),
                }
            }
            // Hashtables.
            CoreNative::InitHashtable => Value::Handle(st.alloc(HandleObj::Hashtable)),
            CoreNative::Save(store) => {
                st.table_insert((h(0).unwrap_or(0) | store, n(1), n(2)), a.get(3).cloned().unwrap_or(Value::Null));
                Value::Bool(true)
            }
            CoreNative::Load(store, def) => match st.tables.get(&(h(0).unwrap_or(0) | store, n(1), n(2))) {
                Some(v) => v.clone(),
                None => match def {
                    LoadDefault::Int => Value::Int(0),
                    LoadDefault::Real => Value::Real(0.0),
                    LoadDefault::Bool => Value::Bool(false),
                    LoadDefault::Null => Value::Null,
                },
            },
            CoreNative::HaveSaved(store) => Value::Bool(st.tables.contains_key(&(h(0).unwrap_or(0) | store, n(1), n(2)))),
            CoreNative::RemoveSaved(store) => {
                st.table_remove((h(0).unwrap_or(0) | store, n(1), n(2)));
                Value::Null
            }
            CoreNative::FlushChildHashtable => {
                let (t, p) = (h(0).unwrap_or(0), n(1));
                st.flush_child_hashtable(t, p);
                Value::Null
            }
            CoreNative::FlushParentHashtable => {
                let t = h(0).unwrap_or(0);
                st.table_retain(|k| k.0 & TABLE_HANDLE_MASK != t);
                Value::Null
            }
            // Triggers and boolexprs.
            CoreNative::CreateTrigger => Value::Handle(st.alloc(HandleObj::Trigger(TriggerObj { enabled: true, ..Default::default() }))),
            CoreNative::ConditionOrFilter => match a.first() {
                Some(Value::Code(f)) => Value::Handle(st.alloc(HandleObj::BoolExpr(BoolExpr::Func(*f)))),
                _ => Value::Null,
            },
            CoreNative::And | CoreNative::Or => match (h(0), h(1)) {
                (Some(x), Some(y)) => Value::Handle(st.alloc(HandleObj::BoolExpr(if matches!(kind, CoreNative::And) { BoolExpr::And(x, y) } else { BoolExpr::Or(x, y) }))),
                _ => Value::Null,
            },
            CoreNative::Not => match h(0) {
                Some(x) => Value::Handle(st.alloc(HandleObj::BoolExpr(BoolExpr::Not(x)))),
                None => Value::Null,
            },
            CoreNative::TriggerAddCondition => match (h(0), h(1)) {
                (Some(t), Some(c)) => {
                    if let Some(HandleObj::Trigger(tr)) = st.handle_mut(t) {
                        tr.conditions.push(Value::Handle(c));
                        return Ok(Value::Handle(c));
                    }
                    Value::Null
                }
                _ => Value::Null,
            },
            CoreNative::TriggerAddAction => match (h(0), a.get(1)) {
                (Some(t), Some(Value::Code(f))) => {
                    let f = *f;
                    if let Some(HandleObj::Trigger(tr)) = st.handle_mut(t) {
                        tr.actions.push(f);
                        return Ok(Value::Code(f));
                    }
                    Value::Null
                }
                _ => Value::Null,
            },
            CoreNative::TriggerRemoveCondition => {
                if let (Some(t), Some(c)) = (h(0), a.get(1).cloned()) {
                    if let Some(HandleObj::Trigger(tr)) = st.handle_mut(t) {
                        if let Some(i) = tr.conditions.iter().position(|v| *v == c) {
                            tr.conditions.remove(i);
                        }
                    }
                }
                Value::Null
            }
            CoreNative::TriggerRemoveAction => {
                if let (Some(t), Some(Value::Code(f))) = (h(0), a.get(1)) {
                    let f = *f;
                    if let Some(HandleObj::Trigger(tr)) = st.handle_mut(t) {
                        if let Some(i) = tr.actions.iter().position(|v| *v == f) {
                            tr.actions.remove(i);
                        }
                    }
                }
                Value::Null
            }
            CoreNative::DestroyTrigger => {
                if let Some(t) = h(0) {
                    if let Some(HandleObj::Trigger(tr)) = st.handle_mut(t) {
                        tr.enabled = false;
                        tr.conditions.clear();
                        tr.actions.clear();
                        tr.player_unit_events.clear();
                        tr.unit_events.clear();
                    }
                    st.unit_event_triggers.remove(&t);
                }
                Value::Null
            }
            CoreNative::TriggerClearConditions | CoreNative::TriggerClearActions => {
                if let Some(HandleObj::Trigger(tr)) = h(0).and_then(|t| st.handle_mut(t)) {
                    if matches!(kind, CoreNative::TriggerClearConditions) {
                        tr.conditions.clear();
                    } else {
                        tr.actions.clear();
                    }
                }
                Value::Null
            }
            CoreNative::TriggerRegisterPlayerUnitEvent => {
                if let Some(t) = h(0) {
                    let p = a.get(1).and_then(|v| st.player_index(v)).unwrap_or(-2);
                    let ev = n(2);
                    if let Some(HandleObj::Trigger(tr)) = st.handle_mut(t) {
                        tr.player_unit_events.push((ev, p));
                    }
                }
                Value::Null
            }
            CoreNative::EnableTrigger | CoreNative::DisableTrigger => {
                if let Some(HandleObj::Trigger(tr)) = h(0).and_then(|t| st.handle_mut(t)) {
                    tr.enabled = matches!(kind, CoreNative::EnableTrigger);
                }
                Value::Null
            }
            CoreNative::IsTriggerEnabled => Value::Bool(matches!(h(0).and_then(|t| st.handles.get(t as usize)), Some(HandleObj::Trigger(tr)) if tr.enabled)),
            CoreNative::TriggerEvaluate => match h(0) {
                Some(t) => Value::Bool(self.trigger_evaluate(host, st, t)?),
                None => Value::Bool(false),
            },
            CoreNative::TriggerExecute => {
                if let Some(t) = h(0) {
                    self.trigger_execute(host, st, t)?;
                }
                Value::Null
            }
            CoreNative::GetTriggeringTrigger => st.ctx.triggering_trigger.map(Value::Handle).unwrap_or(Value::Null),
            CoreNative::ExecuteFunc => {
                if let Some(f) = self.prog.func(&s(0)) {
                    self.call_slice(host, st, f, &[])?;
                }
                Value::Null
            }
            // Event context.
            CoreNative::GetTriggerUnit => st.ctx.trigger_unit.map(Value::Handle).unwrap_or(Value::Null),
            CoreNative::GetAttacker => st.ctx.attacker.map(Value::Handle).unwrap_or(Value::Null),
            CoreNative::GetFilterUnit => st.ctx.filter_unit.map(Value::Handle).unwrap_or(Value::Null),
            CoreNative::GetEnumUnit => st.ctx.enum_unit.map(Value::Handle).unwrap_or(Value::Null),
            CoreNative::GetTriggerEventId => Value::Enum(st.ctx.event_id),
            CoreNative::GetTriggerPlayer => st.ctx.trigger_player.map(|p| st.player(p)).unwrap_or(Value::Null),
            // Timers (common.j). The VM clock is `st.now`; [`Exec::run_timers`] fires them.
            CoreNative::CreateTimer => Value::Handle(st.alloc(HandleObj::Timer(TimerObj::default()))),
            CoreNative::TimerStart => {
                if let Some(t) = h(0) {
                    let func = match a.get(3) {
                        Some(Value::Code(f)) => Some(*f),
                        _ => None,
                    };
                    let (now, live) = (st.now, st.timers_live);
                    st.timer_seq += 1;
                    let seq = st.timer_seq;
                    let mut should_arm = false;
                    if let Some(HandleObj::Timer(tm)) = st.handle_mut(t) {
                        tm.timeout = r(1);
                        tm.periodic = a.get(2).map(Value::truthy).unwrap_or(false);
                        tm.func = func;
                        tm.started = now;
                        tm.paused = None;
                        tm.seq = seq;
                        tm.due = if live { Some(now + f64::from(r(1).max(0.0))) } else { None };
                        should_arm = live;
                    }
                    if should_arm {
                        st.arm_timer(t);
                    }
                }
                Value::Null
            }
            CoreNative::PauseTimer => {
                if let Some(t) = h(0) {
                    let now = st.now;
                    if let Some(HandleObj::Timer(tm)) = st.handle_mut(t) {
                        if let Some(d) = tm.due.take() {
                            tm.paused = Some((d - now).max(0.0));
                        }
                    }
                    st.disarm_timer(t);
                }
                Value::Null
            }
            CoreNative::ResumeTimer => {
                if let Some(t) = h(0) {
                    let now = st.now;
                    let mut armed = false;
                    if let Some(HandleObj::Timer(tm)) = st.handle_mut(t) {
                        if let Some(rem) = tm.paused.take() {
                            tm.due = Some(now + rem);
                            armed = true;
                        }
                    }
                    if armed {
                        st.arm_timer(t);
                    }
                }
                Value::Null
            }
            CoreNative::DestroyTimer => {
                if let Some(t) = h(0) {
                    st.disarm_timer(t);
                    st.release(t);
                }
                Value::Null
            }
            CoreNative::GetExpiredTimer => st.ctx.expired_timer.map(Value::Handle).unwrap_or(Value::Null),
            // Alliances (common.j). `main` writes them (the w3i forces through Blizzard.j).
            CoreNative::SetPlayerAlliance => {
                if let (Some(p), Some(q)) = (a.first().and_then(|v| st.player_index(v)), a.get(1).and_then(|v| st.player_index(v))) {
                    st.alliances.insert((p, q, n(2)), a.get(3).map(Value::truthy).unwrap_or(false));
                }
                Value::Null
            }
            CoreNative::GetPlayerAlliance => Value::Bool(match (a.first().and_then(|v| st.player_index(v)), a.get(1).and_then(|v| st.player_index(v))) {
                (Some(p), Some(q)) => st.alliances.get(&(p, q, n(2))).copied().unwrap_or(false),
                _ => false,
            }),
            CoreNative::IsPlayerAlly | CoreNative::IsPlayerEnemy => {
                let (p, q) = (a.first().and_then(|v| st.player_index(v)), a.get(1).and_then(|v| st.player_index(v)));
                let ally = matches!((p, q), (Some(p), Some(q)) if st.is_ally(p, q));
                Value::Bool(if matches!(kind, CoreNative::IsPlayerAlly) { ally } else { !ally && p.is_some() && q.is_some() })
            }
            CoreNative::IsUnitEnemy | CoreNative::IsUnitAlly => {
                let owner = a.first().and_then(|v| st.unit(v)).map(|u| u.owner);
                let p = a.get(1).and_then(|v| st.player_index(v));
                Value::Bool(match (owner, p) {
                    (Some(o), Some(p)) => matches!(kind, CoreNative::IsUnitAlly) == st.is_ally(p, o),
                    _ => false,
                })
            }
            CoreNative::TimerGetTimeout | CoreNative::TimerGetElapsed | CoreNative::TimerGetRemaining => match h(0).and_then(|t| st.handles.get(t as usize)) {
                Some(HandleObj::Timer(tm)) => Value::Real(match kind {
                    CoreNative::TimerGetTimeout => tm.timeout,
                    CoreNative::TimerGetRemaining => tm.due.map(|d| (d - st.now).max(0.0) as f32).or(tm.paused.map(|p| p as f32)).unwrap_or(0.0),
                    _ => tm.due.map(|d| (f64::from(tm.timeout) - (d - st.now)).max(0.0) as f32).unwrap_or(0.0),
                }),
                _ => Value::Real(0.0),
            },
            // Groups.
            CoreNative::CreateGroup => Value::Handle(st.alloc(HandleObj::Group(Vec::new()))),
            CoreNative::DestroyGroup => {
                if let Some(g) = h(0) {
                    st.release(g);
                }
                Value::Null
            }
            CoreNative::GroupClear => {
                if let Some(HandleObj::Group(v)) = h(0).and_then(|g| st.handle_mut(g)) {
                    v.clear();
                }
                Value::Null
            }
            CoreNative::GroupAddUnit | CoreNative::GroupRemoveUnit => {
                if let (Some(g), Some(u)) = (h(0), h(1)) {
                    if let Some(HandleObj::Group(v)) = st.handle_mut(g) {
                        let present = v.contains(&u);
                        if matches!(kind, CoreNative::GroupAddUnit) {
                            if !present {
                                v.push(u);
                            }
                            return Ok(Value::Bool(!present));
                        }
                        v.retain(|x| *x != u);
                        return Ok(Value::Bool(present));
                    }
                }
                Value::Bool(false)
            }
            CoreNative::IsUnitInGroup => Value::Bool(match (h(0), h(1)) {
                (Some(u), Some(g)) => matches!(st.handles.get(g as usize), Some(HandleObj::Group(v)) if v.contains(&u)),
                _ => false,
            }),
            CoreNative::FirstOfGroup => match h(0).and_then(|g| st.handles.get(g as usize)) {
                Some(HandleObj::Group(v)) => v.first().map(|u| Value::Handle(*u)).unwrap_or(Value::Null),
                _ => Value::Null,
            },
            CoreNative::CountUnitsInGroup => match h(0).and_then(|g| st.handles.get(g as usize)) {
                Some(HandleObj::Group(v)) => Value::Int(v.len() as i32),
                _ => Value::Int(0),
            },
            CoreNative::ForGroup => {
                let members = match h(0).and_then(|g| st.handles.get(g as usize)) {
                    Some(HandleObj::Group(v)) => v.clone(),
                    _ => Vec::new(),
                };
                if let Some(Value::Code(f)) = a.get(1) {
                    let saved = st.ctx.enum_unit;
                    for u in members {
                        st.ctx.enum_unit = Some(u);
                        let r = self.call_slice(host, st, *f, &[]);
                        if r.is_err() {
                            st.ctx.enum_unit = saved;
                            return r;
                        }
                    }
                    st.ctx.enum_unit = saved;
                }
                Value::Null
            }
            // Everything else belongs to the world.
            CoreNative::Host => return host.native(self, st, name, a),
        })
    }
}

/// Every string literal in `text`, in source order (FOUNDATION checkpoint 25).
///
/// The spell layer's `OrderId` encoding is [`crate::spell::order_id`], so an id the map hands to an
/// `Issue*OrderById` native can be decoded back to the order string only if that string is one the
/// script itself wrote. The lexer used here is the parser's own, so escapes and comment stripping
/// are the same as when the script was parsed; a text that does not lex gives no literals.
pub fn string_literals(text: &str) -> Vec<String> {
    match lex(text) {
        Ok(lines) => lines
            .into_iter()
            .flat_map(|(_, tokens)| tokens.into_iter())
            .filter_map(|token| match token {
                Tok::Str(s) => Some(s),
                _ => None,
            })
            .collect(),
        Err(_) => Vec::new(),
    }
}

/// common.j `StringHash` (FOUNDATION checkpoint 18). jassdoc: "Code for the algorithm SStrHash2 via
/// 1997 Dr Dobbs article"; the reversed code (Hive "Bits of Interest", thread 213272) upper-cases
/// ASCII `a`-`z`, reads `/` as `\` and returns Bob Jenkins' `hash(key, len, 0)` (lookup2). The
/// engine returns 0 for the empty string (Hive "StringHash ASM dump", thread 331097, measured
/// `StringHash("")` = 0, `"case"` = 1865766789, `"path/to"` = -1197512958, `"\""` = 633424007).
/// Multi-byte characters were re-hashed in 1.30/1.31 (jassdoc), so a byte >= 0x80 gives `None`.
pub fn string_hash(s: &str) -> Option<i32> {
    if s.is_empty() {
        return Some(0);
    }
    let k: Vec<u8> = s
        .bytes()
        .map(|b| match b {
            b'a'..=b'z' => b - 0x20,
            b'/' => b'\\',
            b => b,
        })
        .collect();
    if k.iter().any(|b| *b >= 0x80) {
        return None;
    }
    fn mix(a: &mut u32, b: &mut u32, c: &mut u32) {
        *a = a.wrapping_sub(*b).wrapping_sub(*c) ^ (*c >> 13);
        *b = b.wrapping_sub(*c).wrapping_sub(*a) ^ (*a << 8);
        *c = c.wrapping_sub(*a).wrapping_sub(*b) ^ (*b >> 13);
        *a = a.wrapping_sub(*b).wrapping_sub(*c) ^ (*c >> 12);
        *b = b.wrapping_sub(*c).wrapping_sub(*a) ^ (*a << 16);
        *c = c.wrapping_sub(*a).wrapping_sub(*b) ^ (*b >> 5);
        *a = a.wrapping_sub(*b).wrapping_sub(*c) ^ (*c >> 3);
        *b = b.wrapping_sub(*c).wrapping_sub(*a) ^ (*a << 10);
        *c = c.wrapping_sub(*a).wrapping_sub(*b) ^ (*b >> 15);
    }
    let word = |i: usize| u32::from(k[i]) | u32::from(k[i + 1]) << 8 | u32::from(k[i + 2]) << 16 | u32::from(k[i + 3]) << 24;
    let (mut a, mut b, mut c) = (0x9e37_79b9u32, 0x9e37_79b9u32, 0u32);
    let mut p = 0;
    while k.len() - p >= 12 {
        a = a.wrapping_add(word(p));
        b = b.wrapping_add(word(p + 4));
        c = c.wrapping_add(word(p + 8));
        mix(&mut a, &mut b, &mut c);
        p += 12;
    }
    c = c.wrapping_add(k.len() as u32);
    for (i, &byte) in k[p..].iter().enumerate() {
        let v = u32::from(byte);
        match i {
            0..=3 => a = a.wrapping_add(v << (8 * i)),
            4..=7 => b = b.wrapping_add(v << (8 * (i - 4))),
            // The first byte of `c` is reserved for the length.
            _ => c = c.wrapping_add(v << (8 * (i - 7))),
        }
    }
    mix(&mut a, &mut b, &mut c);
    Some(c as i32)
}

/// The natives the VM core implements itself (world-independent).
pub fn is_core_native(name: &str) -> bool {
    !matches!(CoreNative::classify(name), CoreNative::Host)
}

impl Program {
    /// Initialise globals in declaration order (library first), as the engine does before `main`.
    pub fn init_globals(&self, host: &mut dyn Host, st: &mut VmState) -> Result<(), VmError> {
        let mut ex = Exec { prog: self };
        for (gi, g) in self.globals.iter().enumerate() {
            if let Some(e) = &g.init {
                st.line = g.line;
                let v = ex.eval_top(host, st, e)?;
                st.globals[gi] = Slot::Scalar(g.ty.coerce(v));
            }
        }
        Ok(())
    }

    /// Functions and natives reachable from `f`: direct calls, `function X` references, and the
    /// code / trigger / boolexpr values the globals it reads hold in `st` (after initialisation).
    pub fn reachable(&self, st: &VmState, f: FnId) -> (BTreeSet<FnId>, BTreeSet<String>) {
        let mut seen = BTreeSet::new();
        let mut natives = BTreeSet::new();
        let mut stack = vec![f];
        while let Some(x) = stack.pop() {
            if !seen.insert(x) {
                continue;
            }
            let mut out = Vec::new();
            for s in &self.funcs[x as usize].body {
                walk_stmt(s, &mut |e| match e {
                    Expr::Call(Callee::Func(g), _) => out.push(*g),
                    Expr::Call(Callee::Native(n), _) => {
                        natives.insert(self.natives[*n as usize].clone());
                    }
                    Expr::Code(g) => out.push(*g),
                    Expr::Var(Var::Global(g)) | Expr::Index(Var::Global(g), _) => {
                        let vals: Vec<&Value> = match &st.globals[*g as usize] {
                            Slot::Scalar(v) => vec![v],
                            Slot::Array(arr) => arr.0.values().collect(),
                        };
                        for v in vals {
                            collect_value(st, v, &mut out);
                        }
                    }
                    _ => {}
                });
            }
            stack.extend(out);
        }
        (seen, natives)
    }
}

impl Program {
    /// Diagnostics: one call chain (function names, `via global X` hops) from `f` to the first
    /// function calling `native`, following the same edges as [`Program::reachable`].
    pub fn reach_path(&self, st: &VmState, f: FnId, native: &str) -> Option<Vec<String>> {
        let mut parent: HashMap<FnId, (FnId, String)> = HashMap::new();
        let mut seen = BTreeSet::new();
        let mut queue = std::collections::VecDeque::from([f]);
        while let Some(x) = queue.pop_front() {
            if !seen.insert(x) {
                continue;
            }
            let mut out: Vec<(FnId, String)> = Vec::new();
            let mut hit = false;
            for s in &self.funcs[x as usize].body {
                walk_stmt(s, &mut |e| match e {
                    Expr::Call(Callee::Func(g), _) => out.push((*g, String::new())),
                    Expr::Call(Callee::Native(n), _) => hit |= self.natives[*n as usize] == native,
                    Expr::Code(g) => out.push((*g, "function ref".into())),
                    Expr::Var(Var::Global(g)) | Expr::Index(Var::Global(g), _) => {
                        let vals: Vec<&Value> = match &st.globals[*g as usize] {
                            Slot::Scalar(v) => vec![v],
                            Slot::Array(arr) => arr.0.values().collect(),
                        };
                        let mut tmp = Vec::new();
                        for v in vals {
                            collect_value(st, v, &mut tmp);
                        }
                        let label = format!("via global {}", self.globals[*g as usize].name);
                        out.extend(tmp.into_iter().map(|t| (t, label.clone())));
                    }
                    _ => {}
                });
            }
            if hit {
                let mut chain = vec![self.funcs[x as usize].name.clone()];
                let mut cur = x;
                while let Some((p, how)) = parent.get(&cur) {
                    chain.push(format!("{} [{}]", self.funcs[*p as usize].name, how));
                    cur = *p;
                }
                chain.reverse();
                return Some(chain);
            }
            for (g, how) in out {
                if !seen.contains(&g) && !parent.contains_key(&g) && g != f {
                    parent.insert(g, (x, how));
                }
                queue.push_back(g);
            }
        }
        None
    }
}

fn collect_value(st: &VmState, v: &Value, out: &mut Vec<FnId>) {
    match v {
        Value::Code(c) => out.push(*c),
        Value::Handle(h) => match st.handles.get(*h as usize) {
            Some(HandleObj::Trigger(t)) => {
                out.extend(t.actions.iter().copied());
                for c in &t.conditions {
                    collect_value(st, c, out);
                }
            }
            Some(HandleObj::BoolExpr(b)) => match b {
                BoolExpr::Func(f) => out.push(*f),
                BoolExpr::And(x, y) | BoolExpr::Or(x, y) => {
                    collect_value(st, &Value::Handle(*x), out);
                    collect_value(st, &Value::Handle(*y), out);
                }
                BoolExpr::Not(x) => collect_value(st, &Value::Handle(*x), out),
            },
            _ => {}
        },
        _ => {}
    }
}

fn walk_expr(e: &Expr, f: &mut dyn FnMut(&Expr)) {
    f(e);
    match e {
        Expr::Index(_, x) | Expr::Not(x) | Expr::Neg(x) => walk_expr(x, f),
        Expr::Call(_, args) => args.iter().for_each(|a| walk_expr(a, f)),
        Expr::Bin(_, a, b) => {
            walk_expr(a, f);
            walk_expr(b, f);
        }
        _ => {}
    }
}

fn walk_stmt(s: &Stmt, f: &mut dyn FnMut(&Expr)) {
    match s {
        Stmt::Set(_, i, e, _, _) => {
            if let Some(i) = i {
                walk_expr(i, f);
            }
            walk_expr(e, f);
        }
        Stmt::Call(c, args, _) => {
            f(&Expr::Call(*c, Vec::new()));
            args.iter().for_each(|a| walk_expr(a, f));
        }
        Stmt::If(arms, els, _) => {
            for (c, b) in arms {
                walk_expr(c, f);
                b.iter().for_each(|s| walk_stmt(s, f));
            }
            els.iter().for_each(|s| walk_stmt(s, f));
        }
        Stmt::Loop(b, _) => b.iter().for_each(|s| walk_stmt(s, f)),
        Stmt::ExitWhen(e, _) => walk_expr(e, f),
        Stmt::Return(e, _) => {
            if let Some(e) = e {
                walk_expr(e, f);
            }
        }
    }
}
