//! What a name can mean in each language, apart from where it is declared.

use crate::lang::Language;

/// Whether `save()` can call a method of the own type. MATLAB calls a method like a function.
pub(super) fn has_implicit_this(family: Option<Language>) -> bool {
    matches!(
        family,
        Some(Language::Java | Language::C | Language::CSharp | Language::Swift | Language::Ruby | Language::Matlab)
    )
}

/// Whether `x.save()` can call a plain function: a module or an object can have it as a value.
pub(super) fn objects_hold_functions(family: Option<Language>) -> bool {
    matches!(family, Some(Language::TypeScript | Language::Python))
}

pub(super) fn has_dynamic_types(family: Option<Language>) -> bool {
    matches!(family, Some(Language::TypeScript | Language::Python | Language::Php | Language::Ruby))
}

/// Modules, types and functions that need no import.
pub(crate) fn is_language_global(family: Option<Language>, name: &str) -> bool {
    match family {
        Some(Language::TypeScript) => matches!(
            name,
            "Array" | "BigInt" | "Boolean" | "Buffer" | "Date" | "Intl" | "JSON" | "Math" | "Number"
                | "Object" | "Promise" | "Reflect" | "RegExp" | "String" | "Symbol" | "console" | "require"
        ),
        Some(Language::Python) => matches!(
            name,
            "bool" | "dict" | "float" | "int" | "len" | "list" | "print" | "set" | "str" | "sum" | "super" | "tuple"
        ),
        Some(Language::Rust) => {
            matches!(name, "std" | "core" | "alloc" | "str" | "Box" | "Option" | "Result" | "String" | "Vec" | "Ok" | "Err" | "Some")
        }
        Some(Language::C) => name == "std",
        _ => false,
    }
}
