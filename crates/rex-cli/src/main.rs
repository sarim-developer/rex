use sha2::{Digest, Sha256};
// REX project orchestration. Cargo and Trunk remain the compiler/bundler tools.
use std::{
    env,
    error::Error,
    fs,
    io::{Read, Write},
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Child, Command},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
type Result<T> = std::result::Result<T, Box<dyn Error>>;
const MARKER: &str = ".rex-owned";
struct ProjectLock(PathBuf);
impl ProjectLock {
    fn acquire(path: PathBuf) -> Result<Self> {
        let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&path)
            .map_err(|e| format!("cannot acquire {}: {e}; another REX command may be running. If a previous process crashed, remove this lock only after confirming it has stopped", path.display()))?;
        let lock = Self(path);
        writeln!(file, "{}", std::process::id())?;
        Ok(lock)
    }
}
impl Drop for ProjectLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
fn run(command: &mut Command) -> Result<()> {
    eprintln!("REX running {command:?}");
    if !command.status()?.success() {
        return Err("command failed; see compiler diagnostics above".into());
    }
    Ok(())
}
fn owned(path: &Path) -> Result<()> {
    if path
        .symlink_metadata()
        .is_ok_and(|m| m.file_type().is_symlink())
        || (path.exists() && !path.join(MARKER).is_file())
    {
        return Err(format!("refusing unmanaged output: {}", path.display()).into());
    }
    fs::create_dir_all(path)?;
    fs::write(path.join(MARKER), "REX generated output v1\n")?;
    Ok(())
}
fn clean(path: &Path) -> Result<()> {
    if !path.exists() {
        return Ok(());
    }
    if path.symlink_metadata()?.file_type().is_symlink() || !path.join(MARKER).is_file() {
        return Err(format!("refusing unmanaged output: {}", path.display()).into());
    }
    fs::remove_dir_all(path)?;
    Ok(())
}
fn scaffold(name: &str) -> Result<()> {
    if name.is_empty()
        || !name.as_bytes()[0].is_ascii_alphabetic()
        || !name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
    {
        return Err("project name must start with a lowercase letter and contain lowercase letters, digits or hyphens".into());
    }
    let root = Path::new(name);
    fs::create_dir(root)?;
    // The installed binary contains the SDK; no paths into the build machine survive.
    let framework = PathBuf::from("vendor/rex");
    let sdk: Vec<(String, String)> = serde_json::from_str(include_str!("../assets/sdk.json"))?;
    let exclusions = sdk
        .iter()
        .filter(|(path, _)| path.starts_with("crates/") && path.ends_with("/Cargo.toml"))
        .map(|(path, _)| format!("vendor/rex/{}", path.trim_end_matches("/Cargo.toml")))
        .chain(std::iter::once("vendor/rex".into()))
        .collect::<Vec<_>>();
    for (path, contents) in sdk {
        let destination = root.join(&framework).join(path);
        fs::create_dir_all(destination.parent().unwrap())?;
        fs::write(destination, contents)?;
    }
    let quoted = |s: &str| serde_json::to_string(s).unwrap();
    let mut cargo = format!("[package]\nname = {}\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n\n[features]\ntest-api = []\n\n[dependencies]\nserde_json = \"1\"\nrex = {{ path = {} }}\n\n[build-dependencies]\nrex-build = {{ path = {} }}\n", quoted(name), quoted(framework.join("crates/rex").to_str().unwrap()), quoted(framework.join("crates/rex-build").to_str().unwrap()));
    cargo.push_str(&format!("\n[target.'cfg(not(target_arch = \"wasm32\"))'.dependencies]\nrex-server = {{ path = {} }}\ntokio = {{ version = \"1\", features = [\"rt\", \"macros\", \"net\"] }}\n\n[target.'cfg(target_arch = \"wasm32\")'.dependencies]\nwasm-bindgen = \"0.2.130\"\nwasm-bindgen-futures = \"0.4.80\"\njs-sys = \"0.3.107\"\nweb-sys = {{ version = \"0.3.107\", features = [\"Window\", \"Document\", \"Element\", \"History\", \"HtmlInputElement\", \"HtmlTextAreaElement\", \"HtmlElement\", \"Event\", \"console\"] }}\n", quoted(framework.join("crates/rex-server").to_str().unwrap())));
    cargo = cargo.replace(
        "[workspace]\n",
        &format!(
            "[workspace]\nexclude = {}\n",
            serde_json::to_string(&exclusions)?
        ),
    );
    fs::write(root.join("Cargo.toml"), cargo)?;
    let files: Vec<(String, String)> =
        serde_json::from_str(include_str!("../assets/template.json"))?;
    for (path, contents) in files {
        let dest = root.join(path);
        fs::create_dir_all(dest.parent().unwrap())?;
        fs::write(dest, contents)?;
    }
    fs::write(
        root.join(".gitignore"),
        "/target/\n/dist/\n/.rex/\n/.rex-cli.lock\n",
    )?;
    fs::write(root.join("README.md"), format!("# {name}\n\nRun `rex dev`, then open http://127.0.0.1:3000.\n\nThis starter includes the REX routing/layout showcase. Edit src/app/page.rs.\nFramework dependencies use the bundled SDK at {}. Commit vendor/rex with the application; the original framework checkout is not required.\n\n`rex build` creates dist; `rex start` serves the production build.\n", framework.display()))?;
    println!("Created {name}\n  cd {name}\n  rex dev");
    Ok(())
}
fn package() -> Result<(String, PathBuf)> {
    let output = Command::new("cargo")
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned().into());
    }
    let value: serde_json::Value = serde_json::from_slice(&output.stdout)?;
    let manifest = env::current_dir()?.join("Cargo.toml");
    let pkg = value["packages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["manifest_path"].as_str() == manifest.to_str())
        .ok_or("run rex from an application package containing Cargo.toml")?;
    Ok((
        pkg["name"].as_str().unwrap().into(),
        PathBuf::from(value["target_directory"].as_str().unwrap()),
    ))
}
fn copy_public(source: &Path, destination: &Path) -> Result<()> {
    if source.symlink_metadata()?.file_type().is_symlink() {
        return Err("public assets cannot be symlinks".into());
    }
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let target = destination.join(entry.file_name());
        if entry.file_type()?.is_symlink() {
            return Err(format!("public asset symlink: {}", entry.path().display()).into());
        }
        if target.exists() {
            return Err(format!(
                "public asset collides with build output: {}",
                target.display()
            )
            .into());
        }
        if entry.file_type()?.is_dir() {
            fs::create_dir(&target)?;
            copy_public(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}
fn asset_manifest(root: &Path, dir: &Path, entries: &mut Vec<serde_json::Value>) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            asset_manifest(root, &entry.path(), entries)?;
        } else {
            entries.push(serde_json::json!({"path": entry.path().strip_prefix(root)?.to_str().ok_or("non-UTF8 asset path")?, "bytes": entry.metadata()?.len()}));
        }
    }
    entries.sort_by(|a, b| a["path"].as_str().cmp(&b["path"].as_str()));
    Ok(())
}
fn artifacts(root: &Path, dir: &Path, files: &mut Vec<serde_json::Value>) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if dir == root && entry.file_name() == "build.json" {
            continue;
        }
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            return Err("build artifacts cannot contain symlinks".into());
        }
        if kind.is_dir() {
            artifacts(root, &entry.path(), files)?;
        } else if kind.is_file() {
            let mut file = fs::File::open(entry.path())?;
            let mut digest = Sha256::new();
            let mut buffer = [0u8; 65536];
            let mut bytes = 0u64;
            loop {
                let count = file.read(&mut buffer)?;
                if count == 0 {
                    break;
                }
                digest.update(&buffer[..count]);
                bytes += count as u64;
            }
            files.push(serde_json::json!({"path":entry.path().strip_prefix(root)?.to_str().ok_or("non-UTF8 artifact path")?, "bytes":bytes, "sha256":format!("{:x}",digest.finalize())}));
        } else {
            return Err("unsupported build artifact type".into());
        }
    }
    files.sort_by(|a, b| a["path"].as_str().cmp(&b["path"].as_str()));
    Ok(())
}
fn verify(output: &Path) -> Result<()> {
    let value: serde_json::Value =
        serde_json::from_reader(fs::File::open(output.join("build.json"))?)?;
    if value["schema"] != 1 {
        return Err("unsupported build manifest schema".into());
    }
    let mut actual = vec![];
    artifacts(output, output, &mut actual)?;
    if value["files"] != serde_json::Value::Array(actual) {
        return Err("build integrity check failed: missing, changed or unexpected artifact; rebuild or redeploy the complete bundle".into());
    }
    Ok(())
}
fn publish(stage: &Path, output: &Path, backup: &Path) -> Result<()> {
    // Keep the old release until the replacement rename succeeds.
    clean(backup)?;
    let had_previous = output.exists();
    if had_previous {
        if output.symlink_metadata()?.file_type().is_symlink() || !output.join(MARKER).is_file() {
            return Err("refusing unmanaged release output".into());
        }
        fs::rename(output, backup)?;
    }
    if let Err(error) = fs::rename(stage, output) {
        if had_previous {
            fs::rename(backup, output).map_err(|restore| {
                format!(
                    "publish failed: {error}; restore failed: {restore}; previous release is {}",
                    backup.display()
                )
            })?;
        }
        return Err(error.into());
    }
    clean(backup)?;
    Ok(())
}
fn project_structure() -> Result<()> {
    package()?;
    if !Path::new("src/main.rs").is_file() {
        return Err("application requires src/main.rs with native --serve support".into());
    }
    let html = fs::read_to_string("index.html")
        .map_err(|e| format!("application requires index.html: {e}"))?;
    if !html.contains("<div id=\"outlet\"></div>") {
        return Err("index.html requires an empty <div id=\"outlet\"></div> mount".into());
    }
    rex_build::generate(Path::new("src/app"))?;
    Ok(())
}
fn build(output: &Path, release: bool, refresh: Option<u16>) -> Result<()> {
    project_structure()?;
    let (name, target) = package()?;
    let routes = rex_build::generate(Path::new("src/app"))?;
    owned(output)?;
    if !Path::new("Cargo.lock").is_file() {
        run(Command::new("cargo").arg("generate-lockfile"))?;
    }
    let public = output.join("public");
    let mut trunk = Command::new("trunk");
    trunk
        .args([
            "build",
            "--skip-version-check",
            "--locked",
            "true",
            "--dist",
        ])
        .arg(&public);
    if release {
        trunk.arg("--release");
    }
    run(&mut trunk)?;
    let trunk_lock = public.join(".trunk-lock");
    if trunk_lock.exists() {
        fs::remove_file(trunk_lock)?;
    }
    if Path::new("public").exists() {
        copy_public(Path::new("public"), &public)?;
    }
    let mut cargo = Command::new("cargo");
    cargo.args(["build", "--locked", "-p", &name]);
    if release {
        cargo.arg("--release");
    }
    run(&mut cargo)?;
    fs::create_dir_all(output.join("server"))?;
    fs::copy(
        target
            .join(if release { "release" } else { "debug" })
            .join(&name),
        output.join("server/application"),
    )?;
    fs::write(output.join("routes.json"), routes.manifest)?;
    if let Some(port) = refresh {
        let index = public.join("index.html");
        let html = fs::read_to_string(&index)?;
        let script = format!(
            r#"<script>(()=>{{let current;setInterval(async()=>{{try{{let r=await fetch('http://127.0.0.1:{port}/revision',{{cache:'no-store'}});let v=await r.text();if(current!==undefined&&current!==v)location.reload();current=v}}catch{{}}}},700)}})()</script>"#
        );
        fs::write(index, html.replace("</body>", &(script + "</body>")))?;
    }
    let mut assets = vec![];
    asset_manifest(&public, &public, &mut assets)?;
    fs::write(
        output.join("assets.json"),
        serde_json::to_string_pretty(&assets)?,
    )?;
    let mut files = vec![];
    artifacts(output, output, &mut files)?;
    fs::write(
        output.join("build.json"),
        serde_json::to_string_pretty(
            &serde_json::json!({"schema":1,"rex":env!("CARGO_PKG_VERSION"),"application":name,"profile":if release {"release"} else {"dev"},"os":env::consts::OS,"arch":env::consts::ARCH,"files":files}),
        )?,
    )?;
    verify(output)?;
    println!("Built {}", output.display());
    Ok(())
}
struct Server(Child);
impl Server {
    fn stop(&mut self) {
        if self.0.try_wait().ok().flatten().is_some() {
            return;
        }
        #[cfg(unix)]
        {
            let _ = Command::new("kill")
                .arg("-TERM")
                .arg(self.0.id().to_string())
                .status();
        }
        #[cfg(not(unix))]
        {
            let _ = self.0.kill();
        }
        for _ in 0..120 {
            if self.0.try_wait().ok().flatten().is_some() {
                return;
            }
            thread::sleep(Duration::from_millis(100));
        }
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        self.stop();
    }
}
fn start(output: &Path, address: &str) -> Result<Server> {
    let output = output.canonicalize()?;
    if !output.join(MARKER).is_file() {
        return Err("not a REX build directory".into());
    }
    verify(&output)?;
    let listener: std::net::SocketAddr = address.parse()?;
    let probe = if listener.ip().is_unspecified() {
        std::net::SocketAddr::new(
            if listener.is_ipv4() {
                std::net::Ipv4Addr::LOCALHOST.into()
            } else {
                std::net::Ipv6Addr::LOCALHOST.into()
            },
            listener.port(),
        )
    } else {
        listener
    };
    // Reject occupied ports before launching, then wait for the new listener.
    drop(TcpListener::bind(address)?);
    let mut server = Server(
        Command::new(output.join("server/application"))
            .arg("--serve")
            .arg(output.join("public"))
            .arg(address)
            .spawn()?,
    );
    for _ in 0..100 {
        if let Some(status) = server.0.try_wait()? {
            return Err(format!("application startup failed: {status}").into());
        }
        if std::net::TcpStream::connect(probe).is_ok() {
            return Ok(server);
        }
        thread::sleep(Duration::from_millis(50));
    }
    Err("application did not become ready within five seconds".into())
}
fn fingerprint(dir: &Path, hash: &mut u64) -> Result<()> {
    use std::hash::{Hash, Hasher};
    let mut entries = fs::read_dir(dir)?.collect::<std::result::Result<Vec<_>, _>>()?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        if matches!(
            entry.file_name().to_str(),
            Some("target" | "dist" | ".rex" | ".git" | "node_modules")
        ) {
            continue;
        }
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            fingerprint(&entry.path(), hash)?;
        } else {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            entry.path().hash(&mut h);
            fs::read(entry.path())?.hash(&mut h);
            *hash = hash.wrapping_add(h.finish());
        }
    }
    Ok(())
}
fn shutdown_signal() -> Arc<std::sync::atomic::AtomicBool> {
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let shared = stop.clone();
    thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("signal runtime");
        runtime.block_on(async {
            #[cfg(unix)]
            {
                let mut terminate =
                    tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                        .expect("SIGTERM handler");
                tokio::select! { _ = tokio::signal::ctrl_c() => {}, _ = terminate.recv() => {} }
            }
            #[cfg(not(unix))]
            {
                let _ = tokio::signal::ctrl_c().await;
            }
        });
        shared.store(true, Ordering::SeqCst);
    });
    stop
}
fn dev(port: u16) -> Result<()> {
    let stop = shutdown_signal();
    let control_port = port.checked_add(1).ok_or("port too large")?;
    let listener = TcpListener::bind(("127.0.0.1", control_port))?;
    let revision = Arc::new(AtomicU64::new(0));
    let shared = revision.clone();
    thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
            let mut request = [0; 1024];
            let _ = stream.read(&mut request);
            let body = shared.load(Ordering::SeqCst).to_string();
            let _ = write!(stream, "HTTP/1.1 200 OK\r\nAccess-Control-Allow-Origin: *\r\nCache-Control: no-store\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}", body.len(), body);
        }
    });
    owned(Path::new(".rex"))?;
    let mut generation = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis();
    let mut output = PathBuf::from(format!(".rex/{generation}"));
    build(&output, false, Some(control_port))?;
    let address = format!("127.0.0.1:{port}");
    let mut server = start(&output, &address)?;
    let mut previous = 0;
    fingerprint(Path::new("."), &mut previous)?;
    println!(
        "REX dev http://{address} — watching source; full browser refresh on successful rebuild"
    );
    loop {
        thread::sleep(Duration::from_millis(500));
        if stop.load(Ordering::SeqCst) {
            return Ok(());
        }
        if let Some(status) = server.0.try_wait()? {
            return Err(format!("application exited: {status}").into());
        }
        let mut next = 0;
        fingerprint(Path::new("."), &mut next)?;
        if next == previous {
            continue;
        }
        previous = next;
        generation += 1;
        let candidate = PathBuf::from(format!(".rex/{generation}"));
        match build(&candidate, false, Some(control_port)) {
            Ok(()) => {
                server.stop();
                server = start(&candidate, &address)?;
                clean(&output)?;
                output = candidate;
                revision.fetch_add(1, Ordering::SeqCst);
            }
            Err(error) => {
                eprintln!("REX rebuild failed: {error}; keeping previous server");
                clean(&candidate)?;
            }
        }
    }
}
fn listen_args(command: &str, args: &[String]) -> Result<(std::net::IpAddr, u16)> {
    let mut host = if command == "start" {
        env::var("REX_HOST").unwrap_or_else(|_| "127.0.0.1".into())
    } else {
        "127.0.0.1".into()
    };
    let mut port = env::var("PORT").unwrap_or_else(|_| "3000".into());
    let mut seen = std::collections::BTreeSet::new();
    if !args.len().is_multiple_of(2) {
        return Err("usage: rex dev|start [--port PORT] (start also accepts --host IP)".into());
    }
    for pair in args.chunks(2) {
        if !seen.insert(&pair[0]) {
            return Err("duplicate listener option".into());
        }
        match pair[0].as_str() {
            "--port" => port = pair[1].clone(),
            "--host" if command == "start" => host = pair[1].clone(),
            _ => return Err("unknown listener option".into()),
        }
    }
    let port = port.parse()?;
    if port == 0 {
        return Err("port must be between 1 and 65535".into());
    }
    Ok((host.parse()?, port))
}
fn main() {
    if let Err(error) = cli() {
        eprintln!("REX: {error}");
        std::process::exit(1);
    }
}
fn cli() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    let command = args.first().map(String::as_str).unwrap_or("help");
    let _lock = if matches!(command, "dev" | "build" | "start" | "clean") {
        Some(ProjectLock::acquire(PathBuf::from(".rex-cli.lock"))?)
    } else {
        None
    };
    match command {
        "new" if args.len() == 2 => scaffold(&args[1]),
        "build" if args.len() == 1 => {
            if Path::new("dist").exists() && !Path::new("dist").join(MARKER).is_file() {
                return Err(
                    "dist is not a REX output; choose an empty project output directory".into(),
                );
            }
            let stage = PathBuf::from(".rex/production");
            owned(Path::new(".rex"))?;
            clean(&stage)?;
            build(&stage, true, None)?;
            publish(&stage, Path::new("dist"), Path::new(".rex/previous"))?;
            Ok(())
        }
        "dev" | "start" => {
            let (host, port) = listen_args(command, &args[1..])?;
            if command == "dev" {
                dev(port)
            } else {
                let mut server = start(
                    Path::new("dist"),
                    &std::net::SocketAddr::new(host, port).to_string(),
                )?;
                let stop = shutdown_signal();
                let status = loop {
                    if stop.load(Ordering::SeqCst) {
                        return Ok(());
                    }
                    if let Some(status) = server.0.try_wait()? {
                        break status;
                    }
                    thread::sleep(Duration::from_millis(100));
                };
                if status.success() {
                    Ok(())
                } else {
                    Err(format!("server exited: {status}").into())
                }
            }
        }
        "routes" if args.len() == 1 => {
            println!("{}", rex_build::generate(Path::new("src/app"))?.manifest);
            Ok(())
        }
        "check" if args.len() == 1 => {
            project_structure()?;
            run(Command::new("cargo").arg("check"))?;
            run(Command::new("cargo").args(["check", "--target", "wasm32-unknown-unknown"]))
        }
        "clean" if args.len() == 1 => {
            clean(Path::new("dist"))?;
            clean(Path::new(".rex"))?;
            println!("Removed REX outputs (Cargo target cache retained)");
            Ok(())
        }
        "doctor" if args.len() == 1 => {
            for tool in ["rustc", "cargo", "trunk", "wasm-bindgen"] {
                run(Command::new(tool).arg("--version"))?;
            }
            let output = Command::new("rustup")
                .args(["target", "list", "--installed"])
                .output()?;
            if !output.status.success()
                || !String::from_utf8_lossy(&output.stdout)
                    .lines()
                    .any(|line| line == "wasm32-unknown-unknown")
            {
                return Err(
                    "install browser target: rustup target add wasm32-unknown-unknown".into(),
                );
            }
            if Path::new("src/app").exists() {
                project_structure()?;
                println!("REX application structure ready");
            } else {
                println!("No src/app in this directory; checked global tooling only");
            }
            println!("REX toolchain ready");
            Ok(())
        }
        "help" | "--help" | "-h" => {
            println!("REX CLI\n  rex new NAME\n  rex dev [--port PORT]\n  rex build\n  rex start [--host IP] [--port PORT]\n  rex routes\n  rex check\n  rex clean\n  rex doctor");
            Ok(())
        }
        "--version" => {
            println!("rex {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        _ => Err("unknown command or arguments; run rex --help".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn temporary(label: &str) -> PathBuf {
        env::temp_dir().join(format!(
            "rex-cli-{label}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }
    #[test]
    fn release_integrity_detects_same_length_edits_and_extra_files() {
        let root = temporary("digest");
        owned(&root).unwrap();
        fs::write(root.join("asset"), "one").unwrap();
        let mut files = vec![];
        artifacts(&root, &root, &mut files).unwrap();
        fs::write(
            root.join("build.json"),
            serde_json::to_vec(&serde_json::json!({"schema":1,"files":files})).unwrap(),
        )
        .unwrap();
        verify(&root).unwrap();
        fs::write(root.join("asset"), "two").unwrap();
        assert!(verify(&root).is_err());
        fs::write(root.join("asset"), "one").unwrap();
        verify(&root).unwrap();
        fs::write(root.join("extra"), "unexpected").unwrap();
        assert!(verify(&root).is_err());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn failed_release_publication_restores_previous_output() {
        let root = temporary("publish");
        fs::create_dir(&root).unwrap();
        let output = root.join("dist");
        owned(&output).unwrap();
        fs::write(output.join("previous"), "keep").unwrap();
        let backup = root.join("backup");
        assert!(publish(&root.join("missing-stage"), &output, &backup).is_err());
        assert_eq!(fs::read_to_string(output.join("previous")).unwrap(), "keep");
        assert!(!backup.exists());
        let stage = root.join("stage");
        owned(&stage).unwrap();
        fs::write(stage.join("next"), "release").unwrap();
        publish(&stage, &output, &backup).unwrap();
        assert!(output.join("next").is_file());
        assert!(!backup.exists());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn production_listener_configuration_rejects_ambiguous_options() {
        let args = |items: &[&str]| items.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            listen_args("start", &args(&["--host", "0.0.0.0", "--port", "4000"])).unwrap(),
            ("0.0.0.0".parse().unwrap(), 4000)
        );
        assert!(listen_args("dev", &args(&["--host", "0.0.0.0"])).is_err());
        assert!(listen_args("start", &args(&["--port", "0"])).is_err());
        assert!(listen_args("start", &args(&["--port", "3000", "--port", "4000"])).is_err());
        assert!(listen_args("start", &args(&["--port"])).is_err());
    }
    #[test]
    fn output_commands_hold_an_exclusive_project_lock() {
        let path = temporary("lock");
        let lock = ProjectLock::acquire(path.clone()).unwrap();
        assert!(ProjectLock::acquire(path.clone()).is_err());
        drop(lock);
        assert!(ProjectLock::acquire(path).is_ok());
    }
    #[test]
    fn clean_preserves_unmanaged_files_and_removes_only_marked_outputs() {
        let root = temporary("ownership");
        fs::create_dir(&root).unwrap();
        fs::write(root.join("user.txt"), "keep").unwrap();
        assert!(clean(&root).is_err());
        assert!(owned(&root).is_err());
        assert_eq!(fs::read_to_string(root.join("user.txt")).unwrap(), "keep");
        let generated = root.join("generated");
        owned(&generated).unwrap();
        fs::write(generated.join("asset"), "generated").unwrap();
        clean(&generated).unwrap();
        assert!(!generated.exists());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn watcher_detects_same_length_edits_additions_and_deletions() {
        let root = temporary("watch");
        fs::create_dir(&root).unwrap();
        let snapshot = || {
            let mut h = 0;
            fingerprint(&root, &mut h).unwrap();
            h
        };
        fs::write(root.join("page.rs"), "one").unwrap();
        let a = snapshot();
        fs::write(root.join("page.rs"), "two").unwrap();
        let b = snapshot();
        assert_ne!(a, b);
        fs::create_dir(root.join("target")).unwrap();
        fs::write(root.join("target/noise"), "ignore").unwrap();
        assert_eq!(b, snapshot());
        fs::write(root.join("new.rs"), "new").unwrap();
        assert_ne!(b, snapshot());
        fs::remove_file(root.join("new.rs")).unwrap();
        assert_eq!(b, snapshot());
        fs::remove_dir_all(root).unwrap();
    }
    #[cfg(unix)]
    #[test]
    fn managed_marker_does_not_authorize_symlink_deletion_or_writes() {
        let root = temporary("symlink");
        fs::create_dir(&root).unwrap();
        let actual = root.join("actual");
        owned(&actual).unwrap();
        let link = root.join("link");
        std::os::unix::fs::symlink(&actual, &link).unwrap();
        assert!(clean(&link).is_err());
        assert!(owned(&link).is_err());
        assert!(actual.exists());
        fs::remove_dir_all(root).unwrap();
    }
}
