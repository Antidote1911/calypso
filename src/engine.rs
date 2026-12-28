//! Petit langage embarqué (Rhai). Un programme ne voit que les variables qu'on
//! lui donne : ni fichiers, ni réseau, ni commandes.
use rhai::{AST, Dynamic, Engine, Scope};

pub struct Program {
    engine: Engine,
    ast: AST,
}
fn short(e: impl std::fmt::Display) -> String {
    e.to_string().lines().next().unwrap_or_default().to_owned()
}
/// Moteur borné : une boucle sans fin s'arrête d'elle-même.
pub fn engine() -> Engine {
    let mut e = Engine::new();
    e.set_max_operations(200_000);
    e.set_max_call_levels(32);
    e.set_max_expr_depths(64, 32);
    e.set_max_string_size(64 * 1024);
    e.set_max_array_size(10_000);
    e.set_max_map_size(1_000);
    e.on_print(|_| {});
    e.on_debug(|_, _, _| {});
    e.register_fn("majuscules", |s: &str| s.to_uppercase());
    e.register_fn("minuscules", |s: &str| s.to_lowercase());
    e.register_fn("sans_accents", crate::clause::strip);
    e.register_fn("chiffres", |n: i64, width: i64| {
        format!("{n:0w$}", w = width.clamp(1, 12) as usize)
    });
    e.register_fn("remplace", |s: &str, mask: &str, by: &str| {
        regex::RegexBuilder::new(mask)
            .size_limit(1 << 20)
            .build()
            .map_or_else(|_| s.to_owned(), |r| r.replace_all(s, by).into_owned())
    });
    e
}
impl Program {
    pub fn new(source: &str) -> Result<Self, String> {
        let engine = engine();
        let ast = engine.compile(source).map_err(short)?;
        Ok(Self { engine, ast })
    }
    fn run(&self, vars: &[(&str, Dynamic)]) -> Result<Dynamic, String> {
        let mut scope = Scope::new();
        for (name, value) in vars {
            scope.push_dynamic(*name, value.clone());
        }
        self.engine
            .eval_ast_with_scope::<Dynamic>(&mut scope, &self.ast)
            .map_err(short)
    }
    /// Valeur finale du programme, en texte.
    pub fn text(&self, vars: &[(&str, Dynamic)]) -> Result<String, String> {
        let out = self.run(vars)?;
        Ok(if out.is_unit() {
            String::new()
        } else {
            out.to_string()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn programs_are_bounded_and_see_only_their_variables() {
        let p = Program::new(r#"majuscules(nom) + "-" + chiffres(n, 3)"#).unwrap();
        let vars = [("nom", "été".into()), ("n", 7_i64.into())];
        assert_eq!(p.text(&vars).unwrap(), "ÉTÉ-007");
        assert!(p.text(&[]).is_err());
        assert!(Program::new("let a = ").is_err());
        assert!(Program::new("loop {}").unwrap().text(&[]).is_err());
        assert!(
            Program::new(r#"open_file("/etc/passwd")"#)
                .unwrap()
                .text(&[])
                .is_err()
        );
        assert!(Program::new(r#"import "x" as y;"#).map_or(true, |p| p.text(&[]).is_err()));
        let p = Program::new(r#"remplace("a1b22", "[0-9]+", "_")"#).unwrap();
        assert_eq!(p.text(&[]).unwrap(), "a_b_");
    }
}
