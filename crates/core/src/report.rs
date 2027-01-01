//! A result as one web page that works without the internet.

use crate::model::{Kind, Level, Mode};
use crate::result::Outcome;
use crate::text::clean;

/// Names come from other programs. Nothing in them may become part of the page's code.
pub fn html(text: &str) -> String {
    clean(&text.replace('\n', " "), "?")
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub fn report(o: &Outcome) -> String {
    let list = |class: &str, lines: &[String]| {
        if lines.is_empty() {
            String::new()
        } else {
            format!("<ul class=\"{class}\">{}</ul>", lines.iter().map(|l| format!("<li>{}</li>", html(l))).collect::<String>())
        }
    };
    let mut body = String::new();
    for g in o.groups() {
        body += &format!("<section class=\"{}\"><h2>{} <small>{}</small></h2>", g.key, html(g.title), g.findings.len());
        if !g.about.is_empty() {
            body += &format!("<p class=\"quiet\">{}</p>", html(&g.about));
        }
        for f in g.findings.iter().map(|i| &o.findings[*i]) {
            let open = if g.key == Level::High.key() { " open" } else { "" };
            body += &format!(
                "<details{open}><summary><span class=\"kind\">{}, {}</span><strong>{}</strong>",
                html(&f.label),
                html(&f.status),
                html(&f.name)
            );
            if !f.known.is_empty() {
                body += &format!("<span class=\"by\">{}</span>", html(&f.known));
            }
            if !f.publisher.is_empty() {
                body += &format!("<span class=\"by\">Signed by {}</span>", html(&f.publisher));
            }
            body += &format!("</summary><div>{}", list("clues", &f.clues));
            if !f.note.is_empty() {
                body += &format!("<p><b>{}</b></p>", html(&f.note));
            }
            body += &if f.change == Kind::Removed {
                "<p>This was there before and is gone now.</p>".into()
            } else {
                format!("<p>{} {}</p>", html(&f.what), html(&f.why))
            };
            body += &format!("<pre>{}</pre>", f.lines().iter().map(|l| html(l)).collect::<Vec<_>>().join("\n"));
            if !f.link.is_empty() {
                body += &format!("<p><b>Link to {}:</b> {}</p>", html(&o.program), html(&f.link));
            } else if g.key != "other" && !o.program.is_empty() {
                body += &format!("<p><b>Link to {}:</b> none found. That doesn't make it harmless.</p>", html(&o.program));
            }
            if f.change != Kind::Removed && !f.undo.is_empty() {
                body += &format!("<p><b>If you don't want it:</b> {}</p>", html(&f.undo));
            }
            if !f.attack.is_empty() {
                body += &format!("<p class=\"ref\">When attackers use this place, MITRE ATT&amp;CK calls it <a href=\"https://attack.mitre.org/techniques/{}/\" rel=\"noreferrer\">{}</a>.</p>", f.attack.replace('.', "/"), f.attack);
            }
            body += "</div></details>";
        }
        body += "</section>";
    }
    if o.findings.is_empty() {
        body = format!("<p class=\"none\">{}</p>", o.nothing());
    }
    let heading = if o.mode == Mode::Changes { "What changed on this PC".to_string() } else { o.heading() };
    include_str!("report.html")
        .replace("{{heading}}", &html(&heading))
        .replace("{{when}}", &html(&o.when()))
        .replace("{{intro}}", &html(&o.intro()))
        .replace("{{version}}", env!("CARGO_PKG_VERSION"))
        .replace("{{notes}}", &list("notes", &o.warnings))
        // Last, so that nothing inside the findings is mistaken for one of the places above.
        .replace("{{body}}", &body)
}
