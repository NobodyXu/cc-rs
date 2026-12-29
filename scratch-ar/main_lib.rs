#![no_std]
#![no_main]
#[repr(C)] #[derive(Clone,Copy)] #[allow(dead_code)] enum E{A,B}
#[repr(C)] struct S{a:E,b:E,c:u16}
use sys::{sum,mul};
#[no_mangle] pub extern "C" fn _start()->!{ let s=S{a:E::B,b:E::B,c:3}; let r=unsafe{sum(&s as *const S as *const u8)}; let f=unsafe{mul(2.0,r as f32)}; unsafe{core::ptr::write_volatile(0x2000_0000 as *mut i32,r+f as i32)}; loop{} }
#[panic_handler] fn p(_:&core::panic::PanicInfo)->!{loop{}}
