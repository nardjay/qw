// qw play — a tiny local playground: type code, press Run, see the output.
// Same pipeline as the terminal: translate -> rustc -> run. Local only.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use crate::{render_all, translate};

pub fn play() {
    let listener = match TcpListener::bind("127.0.0.1:4545") {
        Ok(l) => l,
        Err(_e) => {
            eprintln!("the playground port (4545) is already in use.");
            eprintln!("a qw play window is probably open already — look for it on your taskbar.");
            eprintln!("if nothing is there: close this window, wait a moment, double-click play.bat again.");
            std::process::exit(1);
        }
    };
    println!("qw playground — the window opens by itself (Ctrl+C here stops it)");
    std::env::set_var("NO_COLOR", "1"); // error text goes into HTML — no color codes
    if std::env::var("QW_NO_WINDOW").is_err() {
        open_app_window("http://127.0.0.1:4545");
    }
    for stream in listener.incoming() {
        let mut stream = match stream {
            Ok(s) => s,
            Err(_) => continue,
        };
        // read the whole request: first the headers, then Content-Length bytes
        let mut req = Vec::new();
        let mut chunk = [0u8; 65536];
        let mut content_len: usize = 0;
        let mut header_done = false;
        loop {
            match stream.read(&mut chunk) {
                Ok(0) => break, // client closed the connection
                Ok(n) => {
                    req.extend_from_slice(&chunk[..n]);
                    if !header_done {
                        if let Some(pos) = req.windows(4).position(|w| w == b"\r\n\r\n") {
                            let head = String::from_utf8_lossy(&req[..pos]);
                            content_len = head
                                .lines()
                                .find(|l| l.to_ascii_lowercase().starts_with("content-length:"))
                                .and_then(|l| l.split(':').nth(1))
                                .and_then(|v| v.trim().parse::<usize>().ok())
                                .unwrap_or(0);
                            header_done = true;
                        }
                    }
                    if header_done {
                        let body_start = req.windows(4).position(|w| w == b"\r\n\r\n").map(|p| p + 4).unwrap_or(0);
                        if req.len() >= body_start + content_len {
                            break;
                        }
                    }
                }
                Err(_) => break,
            }
        }
        let req = String::from_utf8_lossy(&req).to_string();
        let path = req.split_whitespace().nth(1).unwrap_or("/").to_string();
        let body = if req.contains("\r\n\r\n") {
            req.split("\r\n\r\n").skip(1).collect::<Vec<_>>().join("\r\n\r\n")
        } else {
            String::new()
        };
        let (ctype, resp_body) = route(&path, &body);
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            ctype,
            resp_body.len()
        );
        let _ = stream.write_all(resp.as_bytes());
        let _ = stream.write_all(resp_body.as_bytes());
    }
}

fn open_app_window(url: &str) -> bool {
    // Windows: Edge/Chrome --app gives a real window.
    // macOS/Linux: just open the default browser — same page, less pretty.
    #[cfg(windows)]
    {
        let candidates = [
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
            r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
            r"C:\Program Files\Google\Chrome\Application\chrome.exe",
            r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
        ];
        let arg = format!("--app={}", url);
        for exe in candidates {
            if std::path::Path::new(exe).exists() {
                if Command::new(exe).args([&arg, "--window-size=940,820"]).spawn().is_ok() {
                    return true;
                }
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        if Command::new("open").args([url]).spawn().is_ok() {
            return true;
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if Command::new("xdg-open").args([url]).spawn().is_ok() {
            return true;
        }
    }
    let _ = url;
    false
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn urldecode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' => {
                let hx = |c: u8| -> Option<u8> {
                    match c {
                        b'0'..=b'9' => Some(c - b'0'),
                        b'a'..=b'f' => Some(c - b'a' + 10),
                        b'A'..=b'F' => Some(c - b'A' + 10),
                        _ => None,
                    }
                };
                if i + 2 < b.len() {
                    if let (Some(h), Some(l)) = (hx(b[i + 1]), hx(b[i + 2])) {
                        out.push(h * 16 + l);
                        i += 3;
                        continue;
                    }
                }
                out.push(b[i]);
                i += 1;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

fn save_path() -> std::path::PathBuf {
    // next to qw itself — portable, no hardcoded home directory
    std::path::PathBuf::from("playground-last.qw")
}

fn route(path: &str, body: &str) -> (&'static str, String) {
    if path == "/save" {
        // save the code into the qw folder: playground-last.qw
        let code = urldecode(body);
        let target = save_path();
        match std::fs::write(&target, &code) {
            Ok(_) => (
                "text/html; charset=utf-8",
                format!("<span style='color:#9ad29a'>saved to playground-last.qw</span>"),
            ),
            Err(e) => (
                "text/html; charset=utf-8",
                format!("<span style='color:#ff9a9a'>could not save: {}</span>", escape_html(&e.to_string())),
            ),
        }
    } else if path == "/saveauto" && !body.is_empty() {
        // background autosave on every run — silent
        let code = urldecode(body);
        let target = save_path();
        let _ = std::fs::write(&target, &code);
        ("text/html; charset=utf-8", "ok".to_string())
    } else if path == "/load" {
        let target = save_path();
        match std::fs::read_to_string(&target) {
            Ok(code) => ("text/plain; charset=utf-8", code),
            Err(_) => (
                "text/html; charset=utf-8",
                "<span style='color:#ff9a9a'>nothing saved yet</span>".to_string(),
            ),
        }
    } else if path == "/run" || path == "/check" {
        // body = encodeURIComponent(code) + "%0A%40%40%40%0A" (= newline @@@ newline) + encodeURIComponent(input lines)
        // split on the ENCODED separator: encoded code can never contain it
        let mut parts = body.splitn(2, "%0A%40%40%40%0A");
        let code = urldecode(parts.next().unwrap_or(""));
        let stdin_data = urldecode(parts.next().unwrap_or(""));
        let html = match translate(&code) {
            Err(ds) => format!(
                "<div class='err'><pre>{}</pre></div>",
                escape_html(&render_all(&ds, "playground.qw", &code))
            ),
            Ok(rust_code) => {
                if path == "/check" {
                    format!(
                        "<div class='ok'>all good — {} lines of Rust generated</div>",
                        rust_code.lines().count()
                    )
                } else {
                    run_program(&rust_code, &stdin_data)
                }
            }
        };
        ("text/html; charset=utf-8", html)
    } else {
        ("text/html; charset=utf-8", PLAY_PAGE.to_string())
    }
}

fn run_program(rust_code: &str, stdin_data: &str) -> String {
    let tmp = std::env::temp_dir().join(format!("qw-play-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&tmp);
    let rs = tmp.join("script.rs");
    let exe = tmp.join("script.exe");
    if std::fs::write(&rs, rust_code).is_err() {
        return err_box("cannot write the generated Rust to a temp folder");
    }
    // no -O: playground runs value fast feedback over machine speed
    let compile = Command::new("rustc")
        .arg("-C")
        .arg("debuginfo=0")
        .arg(&rs)
        .arg("-o")
        .arg(&exe)
        .stderr(Stdio::piped())
        .output();
    let out = match compile {
        Err(e) => return err_box(&format!("cannot start rustc: {}", e)),
        Ok(o) => o,
    };
    if !out.status.success() {
        return err_box(&format!(
            "the qw program is fine, but the generated Rust did not compile — please report this as a qw bug\n{}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    let mut child = match Command::new(&exe)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => return err_box(&format!("cannot start the program: {}", e)),
    };
    if let Some(mut si) = child.stdin.take() {
        let _ = si.write_all(stdin_data.as_bytes());
    }
    let so = child.stdout.take();
    let se = child.stderr.take();
    let t1 = thread::spawn(move || {
        let mut s = String::new();
        if let Some(mut o) = so {
            let _ = o.read_to_string(&mut s);
        }
        s
    });
    let t2 = thread::spawn(move || {
        let mut s = String::new();
        if let Some(mut e) = se {
            let _ = e.read_to_string(&mut s);
        }
        s
    });
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let _ = child.wait();
        let _ = tx.send(());
    });
    if rx.recv_timeout(Duration::from_secs(10)).is_err() {
        return err_box(
            "the program ran longer than 10 s — stopped here (the window itself keeps running).\nif it was waiting for ask(), type the answer lines in the input box below the code.",
        );
    }
    let mut text = t1.join().unwrap_or_default();
    let err_s = t2.join().unwrap_or_default();
    if !err_s.is_empty() {
        text.push_str(&err_s);
    }
    format!("<div class='ok'><pre>{}</pre></div>", escape_html(&text))
}

fn err_box(msg: &str) -> String {
    format!("<div class='err'><pre>{}</pre></div>", escape_html(msg))
}

const PLAY_PAGE: &str = r#"<!doctype html>
<html><head><meta charset="utf-8"><title>qw playground</title>
<style>
 body{font-family:Consolas,monospace;background:#17171c;color:#e6e6e6;margin:14px}
 textarea{width:100%;box-sizing:border-box;font-family:Consolas,monospace;font-size:14px;
   background:#232329;color:#e6e6e6;border:1px solid #3a3a44;border-radius:8px;padding:10px}
 #code{height:280px;white-space:pre;overflow:auto} #inp{height:56px;margin-top:6px}
 button{font-size:15px;padding:8px 26px;margin:8px 8px 8px 0;border:0;border-radius:8px;
   cursor:pointer;background:#7c5cff;color:#fff} #chk{background:#3a3a44}
 #opn{background:#3a3a44} #savn{background:#2c6e49}
 h1{font-size:18px;margin:2px 0 10px;color:#b9a7ff} label{font-size:12px;color:#8a8a96}
 #curf{color:#8a8a96;font-size:12px;margin-left:6px}
 #out{background:#101014;border:1px solid #3a3a44;border-radius:8px;padding:10px;min-height:60px;white-space:pre-wrap}
 .ok pre{margin:0;color:#d7ffd7} .err pre{margin:0;color:#ffb3b3}
 .ok{border-left:4px solid #4caf7d;padding-left:8px} .err{border-left:4px solid #e05555;padding-left:8px}
</style></head><body>
<h1>qw playground — write it, run it, it becomes Rust
  <span id="curf">(scratch code — auto-saves here between visits)</span></h1>
<textarea id="code" spellcheck="false">
# welcome! change anything, then press Run
name = "friend"
say "hello {name}!"
say 2 + 3 * 4

for i in 1..5
    say i * i

ages = {"sam": 12, "kim": 9}
say ages["sam"]
</textarea>
<label>input for ask (one line each, used top to bottom):</label>
<textarea id="inp" spellcheck="false"></textarea>
<div>
<button id="opn" onclick="openPick()">Open a .qw file…</button>
<input type="file" id="filepick" accept=".qw,.txt" style="display:none">
<button onclick="go('/run')">Run</button>
<button id="chk" onclick="go('/check')">Check</button>
<button id="savn" onclick="saveFile()">Save to file…</button>
<span style="color:#8a8a96;font-size:12px"> Ctrl+Enter = Run — your code auto-saves on every run</span>
</div>
<div id="out">press Run to see the output here</div>
<script>
var curName = null;  // file name from Open, remembered by Save to file…
function go(kind){
  var b=document.getElementById('out'); b.innerHTML='<i>running…</i>';
  var x=new XMLHttpRequest(); x.open('POST',kind,true);
  x.onreadystatechange=function(){ if(x.readyState==4){ b.innerHTML=x.responseText; } };
  x.send(encodeURIComponent(document.getElementById('code').value)+"%0A%40%40%40%0A"+encodeURIComponent(document.getElementById('inp').value));
  fetch('/saveauto',{method:'POST',body:encodeURIComponent(document.getElementById('code').value)});
}
function openPick(){
  document.getElementById('filepick').click();
}
document.getElementById('filepick').addEventListener('change', function(){
  var f=this.files[0]; if(!f) return;
  var r=new FileReader();
  r.onload=function(){ document.getElementById('code').value=r.result;
    curName=f.name; document.getElementById('curf').textContent='(your file: '+f.name+')';
    document.getElementById('out').innerHTML='loaded <b>'+f.name.replace(/</g,'&lt;')+'</b> — press Run'; };
  r.readAsText(f); this.value='';
});
function saveFile(){
  var name = curName || 'my-code.qw';
  var blob = new Blob([document.getElementById('code').value], {type:'text/plain'});
  var a=document.createElement('a'); a.href=URL.createObjectURL(blob);
  a.download=name; document.body.appendChild(a); a.click(); a.remove();
  document.getElementById('out').innerHTML='saved <b>'+name.replace(/</g,'&lt;')+'</b> — Edge puts it in Downloads (it will ask if it should keep asking)';
}
(function load(){
  fetch('/load').then(r=>r.text()).then(t=>{
    if(t && t.indexOf('nothing saved')<0){ document.getElementById('code').value=t; }
  });
})();
document.addEventListener('keydown',e=>{if(e.ctrlKey&&e.key=='Enter'){e.preventDefault();go('/run');}});
</script>
</body></html>
"#;
