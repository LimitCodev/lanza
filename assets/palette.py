# Search colors that survive every common display depth, read under color-vision deficiency, and contrast with lanza's BG.
import numpy as np
def lin(c): c=c/255; return np.where(c<=0.04045,c/12.92,((c+0.055)/1.055)**2.4)
def oklab(rgb):
    l=lin(np.asarray(rgb,float))
    M1=np.array([[0.4122214708,0.5363325363,0.0514459929],[0.2119034982,0.6806995451,0.1073969566],[0.0883024619,0.2817188376,0.6299787005]])
    M2=np.array([[0.2104542553,0.7936177850,-0.0040720468],[1.9779984951,-2.4285922050,0.4505937099],[0.0259040371,0.7827717662,-0.8086757660]])
    return np.cbrt(l@M1.T)@M2.T
def lum(rgb): return lin(np.asarray(rgb,float))@np.array([0.2126,0.7152,0.0722])
def contrast(a,b):
    la,lb=lum(a),lum(b); return (np.maximum(la,lb)+0.05)/(np.minimum(la,lb)+0.05)
def q(v,bits): n=(1<<bits)-1; return np.round(np.round(v*n/255)*255/n)
xl=[0,95,135,175,215,255]
XT=np.array([(r,g,b) for r in xl for g in xl for b in xl]+[(8+10*i,)*3 for i in range(24)],float); XTL=oklab(XT)
def xterm(rgb):
    L=oklab(rgb); return XT[np.argmin(((L[:,None,:]-XTL[None])**2).sum(-1),1)]
DEPTHS={
 'rgb666 (18-bit TN panels)':lambda c:np.stack([q(c[:,0],6),q(c[:,1],6),q(c[:,2],6)],1),
 'rgb565 (16-bit)':lambda c:np.stack([q(c[:,0],5),q(c[:,1],6),q(c[:,2],5)],1),
 'rgb555 (15-bit)':lambda c:np.stack([q(c[:,0],5),q(c[:,1],5),q(c[:,2],5)],1),
 'rgb332 (8-bit)':lambda c:np.stack([q(c[:,0],3),q(c[:,1],3),q(c[:,2],2)],1),
 'web-safe 216':lambda c:np.round(c/51)*51,
 'xterm-256':lambda c:np.concatenate([xterm(c[i:i+8192]) for i in range(0,len(c),8192)]),
}
CVD={ # Machado, Oliveira & Fernandes 2009, severity 1.0, linear RGB
 'protan':np.array([[0.152286,1.052583,-0.204868],[0.114503,0.786281,0.099216],[-0.003882,-0.048116,1.051998]]),
 'deutan':np.array([[0.367322,0.860646,-0.227968],[0.280085,0.672501,0.047413],[-0.011820,0.042940,0.968881]]),
 'tritan':np.array([[1.255528,-0.076749,-0.178779],[-0.078411,0.930809,0.147602],[0.004733,0.691367,0.303900]]),
}
def sim(rgb,m):
    l=np.clip(lin(np.asarray(rgb,float))@m.T,0,1)
    return np.where(l<=0.0031308,l*12.92,1.055*l**(1/2.4)-0.055)*255
def worst(c):
    L=oklab(c); return np.max([np.linalg.norm(oklab(f(c))-L,axis=1) for f in DEPTHS.values()],0)
BG=np.array([[0x0A,0x0E,0x1A]],float)
if __name__=='__main__':
    g=np.round(np.arange(64)*255/63)
    C=np.array(np.meshgrid(g,g,g,indexing='ij')).reshape(3,-1).T
    C=C[contrast(C,BG)>=7]
    L=oklab(C); hue=np.degrees(np.arctan2(L[:,2],L[:,1]))%360; chroma=np.hypot(L[:,1],L[:,2])
    W=worst(C)
    def best(lo,hi,n=6):
        idx=np.where((hue>=lo)&(hue<=hi)&(chroma>0.12))[0]
        idx=idx[np.argsort(W[idx]-0.05*chroma[idx])][:n]  # least drift first; chroma breaks near-ties
        for i in idx: print(f'  #{int(C[i,0]):02X}{int(C[i,1]):02X}{int(C[i,2]):02X} hue {hue[i]:.0f} chroma {chroma[i]:.3f} worst dE {W[i]:.4f} contrast {contrast(C[i:i+1],BG)[0]:.1f}')
        return C[idx]
    print('cyan (brand)'); A=best(190,225,3)
    print('orange (Okabe-Ito/Wong pair to blue)'); B=best(45,75,3)
