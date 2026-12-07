fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("target path");
    let name = args.next().expect("package name");
    let files =
        forge_migration::scaffold::ensure(std::path::Path::new(&path), &name).expect("scaffold");
    for file in files {
        println!("{}", file.display());
    }
}
