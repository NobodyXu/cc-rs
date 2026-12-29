set -u
T=thumbv7em-none-eabi
clang --target=$T -fshort-enums -c f.c -o f.o; cp f.o g_a_rather_long_object_name.o
try() { # name, then archive libf.a exists
  echo "--- $1: members: $(ar t libf.a 2>&1 | tr '\n' ' ') size $(wc -c < libf.a)"
  rustc --edition 2021 --target $T -Cpanic=abort -L. -lstatic=f main_bin.rs -o bin1 >o1 2>&1 && echo "bin OK" || { echo "bin FAIL"; grep -E "error" o1 | head -3; }
  rustc --edition 2021 --target $T -Cpanic=abort -L. --crate-type rlib sys.rs -o libsys.rlib >o2 2>&1 && rustc --edition 2021 --target $T -Cpanic=abort --extern sys=libsys.rlib main_lib.rs -o bin2 >o3 2>&1 && echo "lib OK" || { echo "lib FAIL"; cat o2 o3 | grep -E "error" | head -3; }
  rm -f libf.a libsys.rlib bin1 bin2 o1 o2 o3
}
echo "== $(clang --version | head -1)"
ar cqD libf.a f.o; echo "cqD exit $?"; rm -f libf.a
ar cq libf.a f.o;  try "cq"
ar cq libf.a f.o; ar s libf.a; echo "s exit $?"; try "cq + s"
ar cqS libf.a f.o; echo "cqS exit $?"; try "cqS"
ar cqS libf.a g_a_rather_long_object_name.o; try "cqS long name"
ar cqS libf.a f.o; ar cqS libf.a g_a_rather_long_object_name.o; try "cqS twice (duplicate symbols lazily ignored)"
ls $(dirname $(xcrun -f clang 2>/dev/null || which clang)) | grep -iE "^(llvm-)?(ar|ranlib|libtool)" | tr '\n' ' '; echo
