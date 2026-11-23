"""EDDH Runway5.1 block: does borderUV depend linearly on the vertex position? (least squares fit)"""
import mmap,struct,sys
import numpy as np
f=open(r'C:/Program Files/DCS World/Mods/terrains/GermanyColdWar/surface/GermanyColdWar.surface5','rb')
m=mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
B=struct.unpack_from('<Q',m,8)[0]
F={'parametricUVW': (12, 26940, 36281486328),'borderUV': (8, 17960, 36281567160)}
P=np.frombuffer(m[B+F['parametricUVW'][2]:B+F['parametricUVW'][2]+26940],dtype='<f4').reshape(-1,3)
UV=np.frombuffer(m[B+F['borderUV'][2]:B+F['borderUV'][2]+17960],dtype='<f4').reshape(-1,2)
print('UV range',UV.min(0),UV.max(0)); print(UV[:6]); print(P[:6])
A=np.c_[P[:,0],P[:,2],np.ones(len(P))]
for k in range(2):
    c,res,_,_=np.linalg.lstsq(A,UV[:,k],rcond=None); r=UV[:,k]-A@c
    print('fit',k,c,'max err',abs(r).max())
