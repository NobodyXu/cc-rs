fn main(){
 let c=cc::Build::new().get_compiler(); let a=cc::Build::new().get_archiver();
 println!("cargo:warning=compiler {} {:?} archiver {:?}", c.path().display(), c.args(), a.get_program());
 cc::Build::new().file("f.c").compile("f");
}
