#![no_std]
#[link(name="f",kind="static")] extern "C"{pub fn sum(p:*const u8)->i32; pub fn mul(a:f32,b:f32)->f32;}
