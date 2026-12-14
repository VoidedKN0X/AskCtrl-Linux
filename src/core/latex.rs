// SPDX-License-Identifier: GPL-3.0-only
//! TeX maths shown simply: Greek letters, operators, arrows and sets become their Unicode
//! characters, ^ and _ become super- and subscripts where Unicode has them, \frac{a}{b} becomes
//! a/b, \sqrt{x} √x. Anything unknown stays as written, so nothing is lost.

const SYMBOLS: &[(&str, &str)] = &[
    ("alpha", "α"), ("beta", "β"), ("gamma", "γ"), ("delta", "δ"), ("epsilon", "ε"), ("varepsilon", "ε"), ("zeta", "ζ"), ("eta", "η"),
    ("theta", "θ"), ("vartheta", "ϑ"), ("iota", "ι"), ("kappa", "κ"), ("lambda", "λ"), ("mu", "μ"), ("nu", "ν"), ("xi", "ξ"), ("pi", "π"),
    ("varpi", "ϖ"), ("rho", "ρ"), ("sigma", "σ"), ("varsigma", "ς"), ("tau", "τ"), ("upsilon", "υ"), ("phi", "φ"), ("varphi", "φ"),
    ("chi", "χ"), ("psi", "ψ"), ("omega", "ω"), ("Gamma", "Γ"), ("Delta", "Δ"), ("Theta", "Θ"), ("Lambda", "Λ"), ("Xi", "Ξ"), ("Pi", "Π"),
    ("Sigma", "Σ"), ("Upsilon", "Υ"), ("Phi", "Φ"), ("Psi", "Ψ"), ("Omega", "Ω"),
    ("times", "×"), ("cdot", "·"), ("cdots", "⋯"), ("ldots", "…"), ("dots", "…"), ("div", "÷"), ("pm", "±"), ("mp", "∓"),
    ("leq", "≤"), ("le", "≤"), ("geq", "≥"), ("ge", "≥"), ("neq", "≠"), ("ne", "≠"), ("approx", "≈"), ("equiv", "≡"), ("sim", "∼"),
    ("simeq", "≃"), ("cong", "≅"), ("propto", "∝"), ("ll", "≪"), ("gg", "≫"), ("infty", "∞"), ("partial", "∂"), ("nabla", "∇"),
    ("sum", "∑"), ("prod", "∏"), ("int", "∫"), ("iint", "∬"), ("oint", "∮"), ("sqrt", "√"), ("in", "∈"), ("notin", "∉"), ("ni", "∋"),
    ("subset", "⊂"), ("subseteq", "⊆"), ("supset", "⊃"), ("supseteq", "⊇"), ("cup", "∪"), ("cap", "∩"), ("emptyset", "∅"),
    ("varnothing", "∅"), ("forall", "∀"), ("exists", "∃"), ("neg", "¬"), ("lnot", "¬"), ("land", "∧"), ("wedge", "∧"), ("lor", "∨"),
    ("vee", "∨"), ("oplus", "⊕"), ("otimes", "⊗"), ("circ", "∘"), ("bullet", "•"), ("star", "⋆"), ("ast", "∗"),
    ("to", "→"), ("rightarrow", "→"), ("leftarrow", "←"), ("leftrightarrow", "↔"), ("Rightarrow", "⇒"), ("Leftarrow", "⇐"),
    ("Leftrightarrow", "⇔"), ("implies", "⟹"), ("iff", "⟺"), ("mapsto", "↦"), ("uparrow", "↑"), ("downarrow", "↓"),
    ("langle", "⟨"), ("rangle", "⟩"), ("lfloor", "⌊"), ("rfloor", "⌋"), ("lceil", "⌈"), ("rceil", "⌉"), ("perp", "⊥"),
    ("parallel", "∥"), ("angle", "∠"), ("degree", "°"), ("hbar", "ℏ"), ("ell", "ℓ"), ("Re", "ℜ"), ("Im", "ℑ"), ("aleph", "ℵ"),
    ("prime", "′"), ("therefore", "∴"), ("because", "∵"), ("mid", "∣"), ("vert", "|"), ("Vert", "‖"), ("lbrace", "{"), ("rbrace", "}"),
    ("{", "{"), ("}", "}"), ("%", "%"), ("$", "$"), ("&", "&"), ("#", "#"), ("_", "_"), (",", "\u{2009}"), (";", " "), (":", " "),
    ("!", ""), (" ", " "), ("quad", "  "), ("qquad", "    "), ("left", ""), ("right", ""), ("big", ""), ("Big", ""), ("bigg", ""),
    ("Bigg", ""), ("displaystyle", ""), ("textstyle", ""), ("limits", ""), ("nolimits", ""), ("sin", "sin"), ("cos", "cos"),
    ("tan", "tan"), ("log", "log"), ("ln", "ln"), ("exp", "exp"), ("lim", "lim"), ("max", "max"), ("min", "min"), ("det", "det"),
    ("arcsin", "arcsin"), ("arccos", "arccos"), ("arctan", "arctan"), ("sinh", "sinh"), ("cosh", "cosh"), ("tanh", "tanh"),
    ("gcd", "gcd"), ("mod", "mod"), ("bmod", "mod"), ("pmod", "mod"), ("deg", "deg"), ("sup", "sup"), ("inf", "inf"),
    ("N", "ℕ"), ("R", "ℝ"), ("Z", "ℤ"), ("Q", "ℚ"), ("C", "ℂ"),
];

const BLACKBOARD: &[(char, &str)] = &[('N', "ℕ"), ('R', "ℝ"), ('Z', "ℤ"), ('Q', "ℚ"), ('C', "ℂ"), ('P', "ℙ"), ('E', "𝔼")];

fn sup(c: char) -> Option<char> {
    Some(match c {
        '0' => '⁰', '1' => '¹', '2' => '²', '3' => '³', '4' => '⁴', '5' => '⁵', '6' => '⁶', '7' => '⁷', '8' => '⁸', '9' => '⁹',
        '+' => '⁺', '-' | '−' => '⁻', '=' => '⁼', '(' => '⁽', ')' => '⁾', 'n' => 'ⁿ', 'i' => 'ⁱ', 'a' => 'ᵃ', 'b' => 'ᵇ', 'c' => 'ᶜ',
        'd' => 'ᵈ', 'e' => 'ᵉ', 'f' => 'ᶠ', 'g' => 'ᵍ', 'h' => 'ʰ', 'j' => 'ʲ', 'k' => 'ᵏ', 'l' => 'ˡ', 'm' => 'ᵐ', 'o' => 'ᵒ', 'p' => 'ᵖ',
        'r' => 'ʳ', 's' => 'ˢ', 't' => 'ᵗ', 'u' => 'ᵘ', 'v' => 'ᵛ', 'w' => 'ʷ', 'x' => 'ˣ', 'y' => 'ʸ', 'z' => 'ᶻ', 'T' => 'ᵀ', '′' => '′',
        ' ' => ' ',
        _ => return None,
    })
}

fn sub(c: char) -> Option<char> {
    Some(match c {
        '0' => '₀', '1' => '₁', '2' => '₂', '3' => '₃', '4' => '₄', '5' => '₅', '6' => '₆', '7' => '₇', '8' => '₈', '9' => '₉',
        '+' => '₊', '-' | '−' => '₋', '=' => '₌', '(' => '₍', ')' => '₎', 'a' => 'ₐ', 'e' => 'ₑ', 'h' => 'ₕ', 'i' => 'ᵢ', 'j' => 'ⱼ',
        'k' => 'ₖ', 'l' => 'ₗ', 'm' => 'ₘ', 'n' => 'ₙ', 'o' => 'ₒ', 'p' => 'ₚ', 'r' => 'ᵣ', 's' => 'ₛ', 't' => 'ₜ', 'u' => 'ᵤ', 'v' => 'ᵥ',
        'x' => 'ₓ', ' ' => ' ',
        _ => return None,
    })
}

struct P<'a> {
    c: &'a [char],
    i: usize,
}

impl P<'_> {
    fn peek(&self) -> Option<char> {
        self.c.get(self.i).copied()
    }
    fn skip_ws(&mut self) {
        while self.peek().is_some_and(|c| c == ' ') {
            self.i += 1;
        }
    }
    /// One argument: {…} or a single character / command.
    fn arg(&mut self) -> String {
        self.skip_ws();
        match self.peek() {
            Some('{') => {
                self.i += 1;
                let start = self.i;
                let mut depth = 1;
                while let Some(c) = self.peek() {
                    if c == '\\' {
                        self.i += 2;
                        continue;
                    }
                    if c == '{' {
                        depth += 1;
                    } else if c == '}' {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    self.i += 1;
                }
                let inner: String = self.c[start..self.i.min(self.c.len())].iter().collect();
                self.i += 1;
                render(&inner)
            }
            Some('\\') => {
                let start = self.i;
                self.i += 1;
                if self.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
                    while self.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
                        self.i += 1;
                    }
                } else {
                    self.i += 1;
                }
                let s: String = self.c[start..self.i.min(self.c.len())].iter().collect();
                render(&s)
            }
            Some(c) => {
                self.i += 1;
                c.to_string()
            }
            None => String::new(),
        }
    }
    /// An optional [..] argument (\sqrt[3]{x}).
    fn opt(&mut self) -> Option<String> {
        if self.peek() != Some('[') {
            return None;
        }
        let e = self.c[self.i..].iter().position(|c| *c == ']')? + self.i;
        let s: String = self.c[self.i + 1..e].iter().collect();
        self.i = e + 1;
        Some(render(&s))
    }
}

fn script(s: &str, f: fn(char) -> Option<char>, mark: char) -> String {
    let mapped: Option<String> = s.chars().map(f).collect();
    match mapped {
        Some(m) if !s.is_empty() => m,
        _ if s.chars().count() == 1 => format!("{mark}{s}"),
        _ => format!("{mark}({s})"),
    }
}

fn group(s: &str) -> String {
    if s.chars().count() <= 1 || s.chars().all(|c| c.is_alphanumeric() || c == '.') { s.to_string() } else { format!("({s})") }
}

pub fn render(src: &str) -> String {
    let c: Vec<char> = src.chars().collect();
    let mut p = P { c: &c, i: 0 };
    let mut out = String::new();
    while let Some(ch) = p.peek() {
        match ch {
            '\\' => {
                p.i += 1;
                let start = p.i;
                if p.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
                    while p.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
                        p.i += 1;
                    }
                } else if p.peek().is_some() {
                    p.i += 1;
                }
                let name: String = c[start..p.i].iter().collect();
                match name.as_str() {
                    "frac" | "dfrac" | "tfrac" => {
                        let a = p.arg();
                        let b = p.arg();
                        out.push_str(&format!("{}/{}", group(&a), group(&b)));
                    }
                    "binom" => {
                        let a = p.arg();
                        let b = p.arg();
                        out.push_str(&format!("C({a}, {b})"));
                    }
                    "sqrt" => {
                        let n = p.opt();
                        let a = p.arg();
                        let root = match n.as_deref() {
                            Some("3") => "∛",
                            Some("4") => "∜",
                            _ => "√",
                        };
                        out.push_str(root);
                        out.push_str(&group(&a));
                    }
                    "text" | "textrm" | "textbf" | "textit" | "mathrm" | "mathbf" | "mathit" | "mathsf" | "mathtt" | "operatorname" | "boldsymbol" | "mbox" | "hat" | "bar" | "vec" | "tilde" | "dot" | "overline" | "underline" | "mathcal" => {
                        let a = p.arg();
                        let accent = match name.as_str() {
                            "hat" => "\u{0302}",
                            "bar" | "overline" => "\u{0305}",
                            "vec" => "\u{20D7}",
                            "tilde" => "\u{0303}",
                            "dot" => "\u{0307}",
                            _ => "",
                        };
                        out.push_str(&a);
                        if a.chars().count() == 1 {
                            out.push_str(accent);
                        }
                    }
                    "mathbb" => {
                        let a = p.arg();
                        for ch in a.chars() {
                            match BLACKBOARD.iter().find(|(k, _)| *k == ch) {
                                Some((_, v)) => out.push_str(v),
                                None => out.push(ch),
                            }
                        }
                    }
                    "begin" | "end" => {
                        let _ = p.arg();
                        if name == "end" {
                            out.push('\n');
                        }
                    }
                    "\\" => out.push('\n'),
                    _ => match SYMBOLS.iter().find(|(k, _)| *k == name) {
                        Some((_, v)) => out.push_str(v),
                        None => {
                            out.push('\\');
                            out.push_str(&name);
                        }
                    },
                }
            }
            '^' => {
                p.i += 1;
                let a = p.arg();
                out.push_str(&script(&a, sup, '^'));
            }
            '_' => {
                p.i += 1;
                let a = p.arg();
                out.push_str(&script(&a, sub, '_'));
            }
            '{' | '}' => p.i += 1,
            '&' => {
                p.i += 1;
                out.push(' ');
            }
            '~' => {
                p.i += 1;
                out.push(' ');
            }
            '-' => {
                p.i += 1;
                out.push('−');
            }
            '\'' => {
                p.i += 1;
                out.push('′');
            }
            '*' => {
                p.i += 1;
                out.push('∗');
            }
            _ => {
                p.i += 1;
                out.push(ch);
            }
        }
    }
    // Tidy the lines of aligned environments.
    out.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::render;

    #[test]
    fn maths() {
        assert_eq!(render("\\alpha^2 + \\beta_{i}"), "α² + βᵢ");
        assert_eq!(render("\\frac{a+b}{2}"), "(a+b)/2");
        assert_eq!(render("\\sqrt{x}\\cdot y"), "√x· y");
        assert_eq!(render("e^{i\\pi} = -1"), "e^(iπ) = −1");
        assert_eq!(render("\\sum_{n=1}^{\\infty} \\frac{1}{n^2} = \\frac{\\pi^2}{6}"), "∑ₙ₌₁^∞ 1/n² = π²/6");
        assert_eq!(render("x \\in \\mathbb{R}"), "x ∈ ℝ");
        assert_eq!(render("\\text{if } x \\leq 0"), "if x ≤ 0");
        assert_eq!(render("\\unknown{x}"), "\\unknownx");
        assert_eq!(render("\\begin{aligned} a &= b \\\\ c &= d \\end{aligned}"), "a = b\nc = d");
    }
}
