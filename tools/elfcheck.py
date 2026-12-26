# SPDX-License-Identifier: GPL-3.0-only
"""Lists the libraries and functions a built .so imports."""
import struct,sys
d=open(sys.argv[1],"rb").read(); so=struct.unpack_from("<Q",d,40)[0]; n=struct.unpack_from("<H",d,60)[0]
S=[struct.unpack_from("<IIQQQQIIQQ",d,so+64*i) for i in range(n)]
dy=[s for s in S if s[1]==11][0]; st=S[dy[6]]; str_=lambda o:d[st[4]+o:d.index(b"\0",st[4]+o)].decode()
un=[];ex=[]
for i in range(1,dy[5]//24):
    a,info,oth,sh,v,sz=struct.unpack_from("<IBBHQQ",d,dy[4]+24*i); (un if sh==0 else ex).append(str_(a))
dn=[s for s in S if s[1]==6][0]
print("needed",[str_(struct.unpack_from("<QQ",d,dn[4]+16*i)[1]) for i in range(dn[5]//16) if struct.unpack_from("<QQ",d,dn[4]+16*i)[0]==1])
print("exports",len(ex),ex[:30]); print("undefined",len(un)," ".join(sorted(un)))
