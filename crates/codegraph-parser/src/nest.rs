use crate::lang::Language;
use tree_sitter::{Node as TsNode, Parser};

/// A NestJS endpoint: `@Controller('orders')` on the class and `@Get(':id')` on the method.
#[derive(Debug, PartialEq, Eq)]
pub struct NestRoute {
    pub method: &'static str,
    pub path: String,
    /// The name of the method that answers
    pub handler: String,
    /// 1-based line of the decorator
    pub line: i64,
    /// 1-based line of the handler's name
    pub handler_line: i64,
}

/// The endpoints of a file's controllers. Decorators whose path is not a literal are left out, and a
/// prefix from `app.setGlobalPrefix(...)` is not known here.
pub fn nest_routes(lang: Language, source: &str) -> Vec<NestRoute> {
    // Other libraries have a `@Get` as well
    let is_script = matches!(lang, Language::TypeScript | Language::Tsx | Language::JavaScript);
    if !is_script || !source.contains("@nestjs/common") {
        return Vec::new();
    }
    let mut parser = Parser::new();
    if parser.set_language(&lang.ts_language()).is_err() {
        return Vec::new();
    }
    let Some(tree) = parser.parse(source, None) else {
        return Vec::new();
    };

    let mut routes = Vec::new();
    for statement in named_children(tree.root_node()) {
        // The decorator of `@Controller() export class A {}` belongs to the export
        let class = statement.child_by_field_name("declaration").unwrap_or(statement);
        let Some(body) = class.child_by_field_name("body").filter(|b| b.kind() == "class_body") else {
            continue;
        };
        let prefixes = decorators(statement)
            .chain(decorators(class))
            .find_map(|d| read_decorator(d, source).filter(|(name, _)| *name == "Controller"));
        let Some((_, Some(prefixes))) = prefixes else {
            continue;
        };

        // In TypeScript decorators stand before the method, in JavaScript inside it
        let mut before: Vec<TsNode<'_>> = Vec::new();
        for member in named_children(body) {
            match member.kind() {
                "decorator" => before.push(member),
                "comment" => {}
                "method_definition" => {
                    let Some(name) = member.child_by_field_name("name") else {
                        continue;
                    };
                    for decorator in before.drain(..).chain(decorators(member)) {
                        let Some((decorator_name, Some(paths))) = read_decorator(decorator, source) else {
                            continue;
                        };
                        let Some(method) = http_method(decorator_name) else {
                            continue;
                        };
                        for path in prefixes.iter().flat_map(|p| paths.iter().map(|path| join(p, path))) {
                            routes.push(NestRoute {
                                method,
                                path,
                                handler: source[name.byte_range()].to_string(),
                                line: decorator.start_position().row as i64 + 1,
                                handler_line: name.start_position().row as i64 + 1,
                            });
                        }
                    }
                }
                _ => before.clear(),
            }
        }
    }
    routes
}

fn http_method(decorator: &str) -> Option<&'static str> {
    Some(match decorator {
        "Get" => "GET",
        "Post" => "POST",
        "Put" => "PUT",
        "Patch" => "PATCH",
        "Delete" => "DELETE",
        "Head" => "HEAD",
        "Options" => "OPTIONS",
        "All" => "ANY",
        _ => return None,
    })
}

/// The name and the paths of `@Name('a')`, `@Name(['a', 'b'])`, `@Name({ path: 'a' })` or `@Name()`.
/// The paths are `None` when they are only known at run time.
fn read_decorator<'a>(decorator: TsNode<'_>, source: &'a str) -> Option<(&'a str, Option<Vec<&'a str>>)> {
    let call = named_children(decorator).find(|n| n.kind() == "call_expression")?;
    let name = &source[call.child_by_field_name("function")?.byte_range()];
    let argument = named_children(call.child_by_field_name("arguments")?).find(|n| n.kind() != "comment");
    let paths = match argument {
        None => Some(vec![""]),
        Some(options) if options.kind() == "object" => {
            let path = named_children(options)
                .filter(|n| n.kind() == "pair")
                .find(|n| n.child_by_field_name("key").is_some_and(|k| &source[k.byte_range()] == "path"));
            match path {
                Some(pair) => pair.child_by_field_name("value").and_then(|v| read_paths(v, source)),
                None => Some(vec![""]),
            }
        }
        Some(value) => read_paths(value, source),
    };
    Some((name, paths))
}

fn read_paths<'a>(value: TsNode<'_>, source: &'a str) -> Option<Vec<&'a str>> {
    match value.kind() {
        "array" => named_children(value).map(|item| read_text(item, source)).collect(),
        _ => read_text(value, source).map(|text| vec![text]),
    }
}

fn read_text<'a>(value: TsNode<'_>, source: &'a str) -> Option<&'a str> {
    let is_text = match value.kind() {
        "string" => true,
        "template_string" => named_children(value).all(|n| n.kind() != "template_substitution"),
        _ => false,
    };
    let range = value.byte_range();
    is_text.then(|| source.get(range.start + 1..range.end - 1)).flatten()
}

fn join(prefix: &str, path: &str) -> String {
    let parts = [prefix, path].map(|part| part.trim_matches('/'));
    let parts: Vec<&str> = parts.into_iter().filter(|part| !part.is_empty()).collect();
    format!("/{}", parts.join("/"))
}

fn decorators(node: TsNode<'_>) -> impl Iterator<Item = TsNode<'_>> {
    named_children(node).filter(|n| n.kind() == "decorator")
}

fn named_children(node: TsNode<'_>) -> impl Iterator<Item = TsNode<'_>> {
    (0..node.named_child_count()).filter_map(move |i| node.named_child(i))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn routes(lang: Language, source: &str) -> Vec<String> {
        let source = format!("import {{ Controller, Get }} from '@nestjs/common';\n{source}");
        nest_routes(lang, &source)
            .into_iter()
            .map(|r| format!("{} {} {}@{}", r.method, r.path, r.handler, r.handler_line - r.line))
            .collect()
    }

    #[test]
    fn controller_and_method_paths_are_joined() {
        let source = "@UseGuards(Auth)\n@Controller('/orders/')\nexport class Orders {\n\
            constructor(private readonly db: Db) {}\n\
            @Get()\n list() {}\n\
            @Get(':id')\n @Roles('admin') // why\n async one(@Param('id') id: string) { return [1].map((x) => x); }\n\
            @Post(['a', `b`]) create() {}\n\
            @All('*')\n any() {}\n\
            @Get(PATHS.x)\n hidden() {}\n\
            @Get('nope')\n field = 1;\n\
            helper() {}\n}\n";
        let expected = [
            "GET /orders list@1", "GET /orders/:id one@2", "POST /orders/a create@0", "POST /orders/b create@0",
            "ANY /orders/* any@1",
        ];
        for lang in [Language::TypeScript, Language::Tsx] {
            assert_eq!(routes(lang, source), expected);
        }
        let js = "@Controller('x')\nexport class A {\n@Get(':id')\nfind() {}\n}\n";
        assert_eq!(routes(Language::JavaScript, js), ["GET /x/:id find@1"]);
    }

    #[test]
    fn every_form_of_controller_is_read() {
        for (class, path) in [
            ("@Controller() class A", "/x"),
            ("export @Controller('a') class A", "/a/x"),
            ("@Controller({ path: 'a', version: '1' }) export default class A", "/a/x"),
            ("@Controller({ version: '1' }) export class A", "/x"),
        ] {
            assert_eq!(routes(Language::TypeScript, &format!("{class} {{ @Get('x') f() {{}} }}")), [format!("GET {path} f@0")], "{class}");
        }
        for class in ["class A", "@Injectable() class A", "@Controller(PREFIX) class A"] {
            assert_eq!(routes(Language::TypeScript, &format!("{class} {{ @Get('x') f() {{}} }}")), [""; 0], "{class}");
        }
        assert_eq!(nest_routes(Language::TypeScript, "@Controller('a') class A { @Get('x') f() {} }"), []);
    }
}
