use rhai::Dynamic;

/// A value that crosses the script/host boundary. Maps keep their keys sorted.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Value {
    #[default]
    Unit,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Array(Vec<Value>),
    Map(Vec<(String, Value)>),
}

impl Value {
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Float(f) => Some(*f),
            Self::Int(i) => Some(*i as f64),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Int(i) => Some(*i),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Self::Map(m) => m.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn map<const N: usize>(entries: [(&str, Value); N]) -> Self {
        let mut v: Vec<(String, Value)> = entries
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v))
            .collect();
        v.sort_by(|a, b| a.0.cmp(&b.0));
        Self::Map(v)
    }

    pub(crate) fn to_dynamic(&self) -> Dynamic {
        match self {
            Self::Unit => Dynamic::UNIT,
            Self::Bool(b) => Dynamic::from(*b),
            Self::Int(i) => Dynamic::from(*i),
            Self::Float(f) => Dynamic::from(*f),
            Self::Str(s) => Dynamic::from(s.clone()),
            Self::Array(a) => Dynamic::from_array(a.iter().map(Self::to_dynamic).collect()),
            Self::Map(m) => Dynamic::from_map(
                m.iter()
                    .map(|(k, v)| (k.as_str().into(), v.to_dynamic()))
                    .collect(),
            ),
        }
    }

    /// `Err` carries the name of the type that cannot be carried.
    pub(crate) fn from_dynamic(d: &Dynamic) -> Result<Self, String> {
        if d.is_unit() {
            return Ok(Self::Unit);
        }
        if let Ok(b) = d.as_bool() {
            return Ok(Self::Bool(b));
        }
        if let Ok(i) = d.as_int() {
            return Ok(Self::Int(i));
        }
        if let Ok(f) = d.as_float() {
            return Ok(Self::Float(f));
        }
        if d.is_string() {
            return Ok(Self::Str(d.clone().into_string().unwrap_or_default()));
        }
        if d.is_array() {
            let a = d.clone().into_array().map_err(str::to_owned)?;
            return a
                .iter()
                .map(Self::from_dynamic)
                .collect::<Result<_, _>>()
                .map(Self::Array);
        }
        if d.is_map() {
            let m = d.clone().cast::<rhai::Map>();
            return m
                .iter()
                .map(|(k, v)| Self::from_dynamic(v).map(|v| (k.to_string(), v)))
                .collect::<Result<_, _>>()
                .map(Self::Map);
        }
        Err(d.type_name().to_owned())
    }
}
