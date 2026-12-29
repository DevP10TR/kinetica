use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Ty {
    I64,
    U64,
    F64,
    Bool,
    Str,
    List(Box<Ty>),
    Opt(Box<Ty>),
    Struct(String),
    Enum(String),
    /// The address of a function.
    Fn(Vec<Ty>, Box<Ty>),
    Map(Box<Ty>, Box<Ty>),
    /// `bg T`: a function that runs in the background and gives a T.
    Task(Box<Ty>),
    /// The values that a function has with it; only the runtime sees this type.
    Env(Vec<Ty>),
    Unit,
    /// `T` in a function for any type, before a call says what it is.
    Any(String),
    /// Already reported as an error; silences errors that would only follow from it.
    Bad,
}

impl Ty {
    pub fn is_int(&self) -> bool {
        matches!(self, Ty::I64 | Ty::U64)
    }
    pub fn is_num(&self) -> bool {
        matches!(self, Ty::I64 | Ty::U64 | Ty::F64)
    }
    /// Values that live on the heap and are reference counted.
    pub fn is_heap(&self) -> bool {
        matches!(self, Ty::Str | Ty::List(_) | Ty::Opt(_) | Ty::Struct(_) | Ty::Enum(_) | Ty::Map(..) | Ty::Fn(..) | Ty::Task(_))
    }
    pub fn has_bad(&self) -> bool {
        match self {
            Ty::Bad => true,
            Ty::List(t) | Ty::Opt(t) | Ty::Task(t) => t.has_bad(),
            Ty::Map(k, v) => k.has_bad() || v.has_bad(),
            Ty::Fn(a, r) => r.has_bad() || a.iter().any(|t| t.has_bad()),
            _ => false,
        }
    }
    pub fn has_any(&self) -> bool {
        match self {
            Ty::Any(_) => true,
            Ty::List(t) | Ty::Opt(t) | Ty::Task(t) => t.has_any(),
            Ty::Map(k, v) => k.has_any() || v.has_any(),
            Ty::Fn(a, r) => r.has_any() || a.iter().any(|t| t.has_any()),
            _ => false,
        }
    }
    /// The same type with the letters replaced by what they stand for.
    pub fn with(&self, m: &HashMap<String, Ty>) -> Ty {
        match self {
            Ty::Any(n) => m.get(n).unwrap_or(self).clone(),
            Ty::List(t) => Ty::List(Box::new(t.with(m))),
            Ty::Opt(t) => Ty::Opt(Box::new(t.with(m))),
            Ty::Task(t) => Ty::Task(Box::new(t.with(m))),
            Ty::Map(k, v) => Ty::Map(Box::new(k.with(m)), Box::new(v.with(m))),
            Ty::Fn(a, r) => Ty::Fn(a.iter().map(|t| t.with(m)).collect(), Box::new(r.with(m))),
            _ => self.clone(),
        }
    }
    /// Finds out what the letters stand for by looking at a real type.
    pub fn learn(&self, real: &Ty, m: &mut HashMap<String, Ty>) {
        match (self, real) {
            (Ty::Any(n), t) if !t.has_bad() && !t.has_any() && *t != Ty::Unit => {
                m.entry(n.clone()).or_insert(t.clone());
            }
            (Ty::List(a), Ty::List(b)) | (Ty::Opt(a), Ty::Opt(b)) | (Ty::Task(a), Ty::Task(b)) => a.learn(b, m),
            (Ty::Opt(a), b) => a.learn(b, m),
            (Ty::Map(a, b), Ty::Map(c, d)) => {
                a.learn(c, m);
                b.learn(d, m);
            }
            (Ty::Fn(a, r), Ty::Fn(b, s)) => {
                a.iter().zip(b).for_each(|(a, b)| a.learn(b, m));
                r.learn(s, m);
            }
            _ => {}
        }
    }
}

impl std::fmt::Display for Ty {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Ty::I64 => write!(f, "int"),
            Ty::U64 => write!(f, "uint"),
            Ty::F64 => write!(f, "num"),
            Ty::Bool => write!(f, "flag"),
            Ty::Str => write!(f, "text"),
            Ty::List(t) => write!(f, "[{t}]"),
            Ty::Opt(t) => write!(f, "{t}?"),
            Ty::Struct(s) | Ty::Enum(s) | Ty::Any(s) => write!(f, "{s}"),
            Ty::Fn(a, r) => {
                write!(f, "to({})", a.iter().map(|t| t.to_string()).collect::<Vec<_>>().join(", "))?;
                if **r == Ty::Unit { Ok(()) } else { write!(f, " -> {r}") }
            }
            Ty::Map(k, v) => write!(f, "{{{k}: {v}}}"),
            Ty::Task(t) if **t == Ty::Unit => write!(f, "bg"),
            Ty::Task(t) => write!(f, "bg {t}"),
            Ty::Unit | Ty::Env(_) => write!(f, "nothing"),
            Ty::Bad => write!(f, "unknown"),
        }
    }
}

/// Numbers the types a program uses and writes the table the runtime needs to
/// print, compare, clone and free values.
#[derive(Default, Clone)]
pub struct TypeTable {
    /// The number of the first type. Constants begin with the same one.
    pub first: u32,
    ids: HashMap<Ty, u32>,
    list: Vec<Ty>,
}

impl TypeTable {
    pub fn id(&mut self, t: &Ty) -> u32 {
        if let Some(i) = self.ids.get(t) {
            return *i;
        }
        let i = self.first + self.list.len() as u32;
        self.ids.insert(t.clone(), i);
        self.list.push(t.clone());
        i
    }
    /// Format per type: tag byte, then payload. See `kinrt::set_types`.
    pub fn encode(&mut self, structs: &HashMap<String, Vec<(String, Ty)>>, enums: &HashMap<String, Vec<(String, Vec<(String, Ty)>)>>) -> Vec<u8> {
        let mut recs: Vec<Vec<u8>> = vec![];
        let mut i = 0;
        let text = |b: &mut Vec<u8>, s: &str| {
            b.extend((s.len() as u32).to_le_bytes());
            b.extend(s.as_bytes());
        };
        while i < self.list.len() {
            let mut b = vec![];
            match self.list[i].clone() {
                Ty::I64 => b.push(0),
                Ty::U64 => b.push(1),
                Ty::F64 => b.push(2),
                Ty::Bool => b.push(3),
                Ty::Str => b.push(4),
                Ty::List(t) => {
                    b.push(5);
                    b.extend(self.id(&t).to_le_bytes());
                }
                Ty::Opt(t) => {
                    b.push(6);
                    b.extend(self.id(&t).to_le_bytes());
                }
                Ty::Struct(n) => {
                    b.push(7);
                    text(&mut b, &n);
                    let fs = structs.get(&n).cloned().unwrap_or_default();
                    b.extend((fs.len() as u32).to_le_bytes());
                    for (f, t) in fs {
                        text(&mut b, &f);
                        b.extend(self.id(&t).to_le_bytes());
                    }
                }
                Ty::Map(k, v) => {
                    b.push(8);
                    b.extend(self.id(&k).to_le_bytes());
                    b.extend(self.id(&v).to_le_bytes());
                }
                Ty::Enum(n) => {
                    b.push(9);
                    text(&mut b, &n);
                    let vs = enums.get(&n).cloned().unwrap_or_default();
                    b.extend((vs.len() as u32).to_le_bytes());
                    for (v, fs) in vs {
                        text(&mut b, &v);
                        b.extend((fs.len() as u32).to_le_bytes());
                        for (f, t) in fs {
                            text(&mut b, &f);
                            b.extend(self.id(&t).to_le_bytes());
                        }
                    }
                }
                Ty::Fn(..) => b.push(10),
                Ty::Env(v) => {
                    b.push(11);
                    b.extend((v.len() as u32).to_le_bytes());
                    for t in v {
                        b.extend(self.id(&t).to_le_bytes());
                    }
                }
                Ty::Task(_) => b.push(12),
                Ty::Unit | Ty::Any(_) | Ty::Bad => b.push(0),
            }
            recs.push(b);
            i += 1;
        }
        let mut out = (recs.len() as u32).to_le_bytes().to_vec();
        out.extend(recs.concat());
        out
    }
}
