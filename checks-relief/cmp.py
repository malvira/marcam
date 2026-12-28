# cmp.py a.png b.png [diffmask.ppm]: differing pixels, max channel difference (pure Python PNG reader, 8-bit, no interlace)
import sys, zlib, struct
def read(p):
    d=open(p,'rb').read(); assert d[:8]==b'\x89PNG\r\n\x1a\n'; i=8; idat=b''
    while i<len(d):
        n,=struct.unpack('>I',d[i:i+4]); t=d[i+4:i+8]; c=d[i+8:i+8+n]; i+=12+n
        if t==b'IHDR': w,h,bd,ct,_,_,il=struct.unpack('>IIBBBBB',c); assert bd==8 and il==0, (bd,il)
        elif t==b'IDAT': idat+=c
    bpp={2:3,6:4,0:1,4:2}[ct]; raw=zlib.decompress(idat); s=w*bpp; out=bytearray(h*s); prev=bytearray(s); k=0
    for y in range(h):
        f=raw[k]; line=bytearray(raw[k+1:k+1+s]); k+=1+s
        for x in range(s):
            a=line[x-bpp] if x>=bpp else 0; b=prev[x]; c=prev[x-bpp] if x>=bpp else 0
            if f==1: line[x]=(line[x]+a)&255
            elif f==2: line[x]=(line[x]+b)&255
            elif f==3: line[x]=(line[x]+((a+b)>>1))&255
            elif f==4:
                pa=abs(b-c); pb=abs(a-c); pc=abs(a+b-2*c)
                line[x]=(line[x]+(a if pa<=pb and pa<=pc else b if pb<=pc else c))&255
        out[y*s:(y+1)*s]=line; prev=line
    return w,h,bpp,out
w,h,bpp,a=read(sys.argv[1]); w2,h2,bpp2,b=read(sys.argv[2])
if (w,h,bpp)!=(w2,h2,bpp2): print("SIZE",(w,h,bpp),(w2,h2,bpp2)); sys.exit()
n=0; mx=0; x0=y0=10**9; x1=y1=-1; mask=bytearray(w*h*3)
for p in range(w*h):
    o=p*bpp; dd=max(abs(a[o+j]-b[o+j]) for j in range(bpp))
    if dd:
        n+=1; mx=max(mx,dd); x,y=p%w,p//w; x0=min(x0,x);x1=max(x1,x);y0=min(y0,y);y1=max(y1,y); mask[p*3:p*3+3]=b'\xff\x00\xff'
    else:
        mask[p*3:p*3+3]=bytes(v//3 for v in a[o:o+3])
print(f"{n} px differ of {w*h}, max channel diff {mx}, bbox {(x0,y0,x1,y1) if n else None}")
if n and len(sys.argv)>3: open(sys.argv[3],'wb').write(b'P6 %d %d 255\n'%(w,h)+bytes(mask))
