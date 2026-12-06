fn main() {
    println!("cargo:rerun-if-changed=assets/template.json");
    println!("cargo:rerun-if-changed=assets/sdk.json");
}
