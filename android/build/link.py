# SPDX-License-Identifier: GPL-3.0-only
# creates empty stub libraries, so that the linker can record the Android system libraries as dependencies
import subprocess,sys,os
lld,out=sys.argv[1],sys.argv[2]; os.makedirs(out,exist_ok=True)
open(out+"/e.s","w").write("")
import struct
# minimal empty AArch64 ELF object
eh=b"\x7fELF"+bytes([2,1,1,0])+bytes(8)+struct.pack("<HHIQQQIHHHHHH",1,183,1,0,0,64,0,64,0,0,64,2,1)
sh=bytes(64)+struct.pack("<IIQQQQIIQQ",1,3,0,0,64+128,11,0,0,1,0)
open(out+"/e.o","wb").write(eh+sh+b"\0.shstrtab\0")
for l in ("c","m","dl","log","android","EGL","GLESv3","GLESv2","OpenSLES","mediandk","aaudio"):
    subprocess.check_call([lld,"-flavor","gnu","-shared","-m","aarch64linux","-soname",f"lib{l}.so","-o",f"{out}/lib{l}.so",out+"/e.o"])
