//! As cores do código que aparece na resposta do agente: um leitor pequeno,
//! um só para todas as línguas (palavras-chave, textos, números, comentários,
//! chamadas e, no shell, o comando, as opções e as variáveis). Não entende o
//! código: só separa o que ajuda a ler, nas cores do editor de SQL.

use eframe::egui::Color32;

use crate::banco::sql;
use crate::tema::Paleta;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Classe {
    #[default]
    Comum,
    Chave,
    Texto,
    Numero,
    Comentario,
    /// O nome de uma função chamada ou, no shell, o comando.
    Chamada,
    /// Uma opção ("--force") ou variável ("$HOME") do shell.
    Opcao,
}

impl Classe {
    pub fn cor(self, p: &Paleta) -> Color32 {
        match self {
            Classe::Comum => p.terminal_texto,
            Classe::Chave => p.destaque,
            Classe::Texto => p.ok,
            Classe::Numero => p.ansi[4],
            Classe::Comentario => p.suave,
            Classe::Chamada => p.ansi[6],
            Classe::Opcao => p.alerta,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Familia {
    /// Chaves e "//": Go, Rust, TypeScript, Java, C...
    Chaves,
    /// "#" comenta: Python, Ruby, YAML, TOML...
    Cerquilha,
    Shell,
    Sql,
    Marcacao,
    /// Texto, saída de comando, diff: fica como o Claude Code desenhou.
    Nenhuma,
}

fn familia(lingua: &str, texto: &str) -> Familia {
    match lingua.to_ascii_lowercase().as_str() {
        "bash" | "sh" | "zsh" | "fish" | "shell" | "console" | "powershell" | "ps1" | "pwsh" | "bat" | "cmd" | "dockerfile" => Familia::Shell,
        "sql" | "mysql" | "postgres" | "postgresql" | "plsql" | "tsql" | "sqlite" => Familia::Sql,
        "python" | "py" | "ruby" | "rb" | "yaml" | "yml" | "toml" | "ini" | "env" | "conf" | "r" | "perl" | "elixir" | "makefile" | "make" => {
            Familia::Cerquilha
        }
        "html" | "xml" | "svg" | "vue" | "svelte" => Familia::Marcacao,
        "text" | "txt" | "plaintext" | "log" | "diff" | "patch" | "md" | "markdown" | "mermaid" | "plantuml" | "puml" | "csv" => Familia::Nenhuma,
        "" => adivinhar(texto),
        _ => Familia::Chaves,
    }
}

/// Os programas que abrem uma linha de comando.
const COMANDOS: &[&str] = &[
    "apt",
    "brew",
    "cargo",
    "cat",
    "cd",
    "chmod",
    "cp",
    "curl",
    "docker",
    "echo",
    "export",
    "gh",
    "git",
    "go",
    "kubectl",
    "ls",
    "make",
    "mkdir",
    "mv",
    "node",
    "npm",
    "npx",
    "pip",
    "pnpm",
    "psql",
    "python",
    "python3",
    "rm",
    "ssh",
    "sudo",
    "systemctl",
    "yarn",
];

/// Um bloco sem a língua escrita: só ganha cor quando parece código.
fn adivinhar(texto: &str) -> Familia {
    let linhas: Vec<&str> = texto.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let Some(primeira) = linhas.first() else { return Familia::Nenhuma };
    let palavra = primeira.trim_start_matches("$ ").split_whitespace().next().unwrap_or_default();
    if primeira.starts_with("#!") || primeira.starts_with("./") || COMANDOS.contains(&palavra) {
        return Familia::Shell;
    }
    if ["SELECT", "INSERT", "UPDATE", "DELETE", "CREATE", "ALTER", "WITH"].contains(&palavra) {
        return Familia::Sql;
    }
    let de_codigo = |l: &&&str| l.ends_with(['{', '}', ';', '[', ']']) || l.ends_with("},") || l.ends_with("),") || l.contains(" = ") || l.contains("=>");
    if linhas.iter().filter(de_codigo).count() * 2 >= linhas.len() { Familia::Chaves } else { Familia::Nenhuma }
}

/// Em ordem alfabética (a busca é binária).
const PALAVRAS_CHAVE: &[&str] = &[
    "False",
    "None",
    "Self",
    "True",
    "abstract",
    "and",
    "as",
    "async",
    "await",
    "break",
    "case",
    "catch",
    "chan",
    "class",
    "const",
    "continue",
    "crate",
    "debugger",
    "def",
    "default",
    "defer",
    "del",
    "do",
    "elif",
    "else",
    "end",
    "enum",
    "except",
    "export",
    "extends",
    "extern",
    "false",
    "final",
    "finally",
    "fn",
    "for",
    "from",
    "func",
    "function",
    "go",
    "goto",
    "if",
    "impl",
    "implements",
    "import",
    "in",
    "instanceof",
    "interface",
    "is",
    "lambda",
    "let",
    "loop",
    "map",
    "match",
    "mod",
    "module",
    "move",
    "mut",
    "namespace",
    "new",
    "nil",
    "not",
    "null",
    "or",
    "package",
    "pass",
    "private",
    "protected",
    "pub",
    "public",
    "raise",
    "range",
    "readonly",
    "ref",
    "return",
    "select",
    "self",
    "static",
    "struct",
    "super",
    "switch",
    "this",
    "throw",
    "trait",
    "true",
    "try",
    "type",
    "typeof",
    "undefined",
    "unsafe",
    "use",
    "using",
    "val",
    "var",
    "void",
    "where",
    "while",
    "with",
    "yield",
];

const CHAVE_NO_SHELL: &[&str] =
    &["case", "do", "done", "elif", "else", "esac", "export", "fi", "for", "function", "if", "in", "local", "return", "then", "while"];

/// A classe de cada caractere de `texto`; nada quando ele não parece código.
pub fn classes(lingua: &str, texto: &str) -> Option<Vec<Classe>> {
    let familia = familia(lingua, texto);
    if familia == Familia::Nenhuma {
        return None;
    }
    let t: Vec<char> = texto.chars().collect();
    let mut saida = vec![Classe::Comum; t.len()];
    let comeca = |i: usize, s: &str| s.chars().enumerate().all(|(n, c)| t.get(i + n) == Some(&c));
    let ate_o_fim_da_linha = |i: usize| t[i..].iter().position(|c| *c == '\n').map_or(t.len(), |n| i + n);
    let ate_depois_de = |i: usize, fecha: &str| (i..t.len()).find(|j| comeca(*j, fecha)).map_or(t.len(), |j| j + fecha.chars().count());
    // No shell, a próxima palavra é o comando.
    let mut comando = true;
    let mut i = 0;
    while i < t.len() {
        let c = t[i];
        let depois_de_espaco = i == 0 || t[i - 1].is_whitespace();
        let (fim, classe) = match c {
            '\n' => {
                // A barra no fim continua o comando na linha de baixo.
                comando = i == 0 || t[i - 1] != '\\';
                (i + 1, Classe::Comum)
            }
            _ if c.is_whitespace() => (i + 1, Classe::Comum),
            '/' if familia == Familia::Chaves && comeca(i, "//") => (ate_o_fim_da_linha(i), Classe::Comentario),
            '/' if matches!(familia, Familia::Chaves | Familia::Sql) && comeca(i, "/*") => (ate_depois_de(i + 2, "*/"), Classe::Comentario),
            '-' if familia == Familia::Sql && comeca(i, "--") => (ate_o_fim_da_linha(i), Classe::Comentario),
            '<' if familia == Familia::Marcacao && comeca(i, "<!--") => (ate_depois_de(i, "-->"), Classe::Comentario),
            '<' if familia == Familia::Marcacao => {
                let nome = i + 1 + usize::from(t.get(i + 1) == Some(&'/'));
                (fim_da_palavra(&t, nome).max(i + 1), Classe::Chave)
            }
            '#' if matches!(familia, Familia::Cerquilha | Familia::Shell) && depois_de_espaco => (ate_o_fim_da_linha(i), Classe::Comentario),
            '"' | '\'' | '`' => match fim_do_texto(&t, i) {
                Some(fim) => {
                    comando = false;
                    (fim, Classe::Texto)
                }
                // Uma aspa sem par: um apóstrofo ou o tempo de vida do Rust.
                None => (i + 1, Classe::Comum),
            },
            '$' if familia == Familia::Shell => {
                comando = false;
                let inicio = i + 1 + usize::from(t.get(i + 1) == Some(&'{'));
                (fim_da_palavra(&t, inicio).max(i + 1), Classe::Opcao)
            }
            '-' if familia == Familia::Shell && depois_de_espaco => {
                let fim = (i..t.len()).find(|j| t[*j].is_whitespace() || t[*j] == '=').unwrap_or(t.len());
                (fim, Classe::Opcao)
            }
            '|' | ';' | '&' | '(' if familia == Familia::Shell => {
                comando = true;
                (i + 1, Classe::Comum)
            }
            _ if c.is_ascii_digit() => {
                let fim = (i..t.len()).find(|j| !(t[*j].is_ascii_alphanumeric() || matches!(t[*j], '_' | '.'))).unwrap_or(t.len());
                (fim, Classe::Numero)
            }
            _ if c.is_alphabetic() || c == '_' || (familia == Familia::Shell && matches!(c, '.' | '/' | '~')) => {
                let no_shell = familia == Familia::Shell;
                let mut fim = fim_da_palavra(&t, i);
                while no_shell && fim < t.len() && matches!(t[fim], '-' | '.' | '/' | '~' | ':' | '@') {
                    fim = fim_da_palavra(&t, fim + 1);
                }
                let palavra: String = t[i..fim].iter().collect();
                let classe = match familia {
                    Familia::Sql if sql::palavra_chave(&palavra) => Classe::Chave,
                    Familia::Shell if CHAVE_NO_SHELL.contains(&palavra.as_str()) => Classe::Chave,
                    Familia::Shell => {
                        // "NOME=valor" antes do comando não é o comando.
                        let atribui = t.get(fim) == Some(&'=') || (i > 0 && t[i - 1] == '=');
                        let e_o_comando = comando && !atribui;
                        comando &= atribui;
                        if e_o_comando { Classe::Chamada } else { Classe::Comum }
                    }
                    Familia::Chaves | Familia::Cerquilha if PALAVRAS_CHAVE.binary_search(&palavra.as_str()).is_ok() => Classe::Chave,
                    _ if t.get(fim) == Some(&'(') => Classe::Chamada,
                    _ => Classe::Comum,
                };
                (fim, classe)
            }
            _ => (i + 1, Classe::Comum),
        };
        saida[i..fim].fill(classe);
        i = fim;
    }
    Some(saida)
}

fn fim_da_palavra(t: &[char], inicio: usize) -> usize {
    (inicio..t.len()).find(|j| !(t[*j].is_alphanumeric() || t[*j] == '_')).unwrap_or(t.len())
}

/// Depois da aspa que fecha a de `inicio`. Só a crase atravessa linhas.
fn fim_do_texto(t: &[char], inicio: usize) -> Option<usize> {
    let aspa = t[inicio];
    let mut j = inicio + 1;
    while j < t.len() {
        match t[j] {
            '\\' => j += 1,
            '\n' if aspa != '`' => return None,
            c if c == aspa => return Some(j + 1),
            _ => {}
        }
        j += 1;
    }
    None
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Os pedaços com cor, na ordem.
    fn pedacos(lingua: &str, texto: &str) -> Vec<(Classe, String)> {
        let mut lista: Vec<(Classe, String)> = Vec::new();
        for (c, classe) in texto.chars().zip(classes(lingua, texto).expect("é código")) {
            match lista.last_mut() {
                Some((k, s)) if *k == classe => s.push(c),
                _ => lista.push((classe, c.to_string())),
            }
        }
        lista.retain(|(c, _)| *c != Classe::Comum);
        lista
    }

    fn p(classe: Classe, texto: &str) -> (Classe, String) {
        (classe, texto.into())
    }

    #[test]
    fn as_palavras_estao_em_ordem_para_a_busca() {
        assert!(PALAVRAS_CHAVE.is_sorted());
    }

    #[test]
    fn go_com_comentario_texto_e_chamada() {
        use Classe::*;
        let codigo = "var versao = \"dev\"\n// com 'aspas'\nlog.Printf(\"v%s\", versao, 10)";
        assert_eq!(
            pedacos("go", codigo),
            [p(Chave, "var"), p(Texto, "\"dev\""), p(Comentario, "// com 'aspas'"), p(Chamada, "Printf"), p(Texto, "\"v%s\""), p(Numero, "10")]
        );
    }

    #[test]
    fn shell_com_comando_opcao_e_variavel() {
        use Classe::*;
        assert_eq!(
            pedacos("bash", "cd ~/loja-web && npm test --max=2 \"$X\" # fim\nCI=sim make $ALVO"),
            [
                p(Chamada, "cd"),
                p(Chamada, "npm"),
                p(Opcao, "--max"),
                p(Numero, "2"),
                p(Texto, "\"$X\""),
                p(Comentario, "# fim"),
                p(Chamada, "make"),
                p(Opcao, "$ALVO")
            ]
        );
    }

    #[test]
    fn reconhece_codigo_sem_a_lingua_e_deixa_o_texto_em_paz() {
        assert_eq!(familia("", "git status"), Familia::Shell);
        assert_eq!(familia("", "SELECT 1"), Familia::Sql);
        assert_eq!(familia("", "{\n  \"a\": 1\n}"), Familia::Chaves);
        assert!(classes("", "linha um").is_none());
        assert!(classes("", "Corrige o cupom para o caso de sobra\n\nO total ficava negativo.").is_none());
        assert!(classes("diff", "- a\n+ b").is_none());
    }

    #[test]
    fn aspa_sem_par_nao_pinta_o_resto() {
        assert_eq!(pedacos("rust", "fn a<'a>(x: &'a str)")[0], p(Classe::Chave, "fn"));
        assert!(classes("ts", "não é d'água\nvar x").unwrap().iter().all(|c| *c != Classe::Texto));
    }
}
