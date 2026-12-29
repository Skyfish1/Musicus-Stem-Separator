"""Generate FP32 operator graphs only. No model parameters or audio are embedded.
Adapted from the DeFormer layers. See assets/LICENSE-DeFormer.txt.
Developer dependency: onnx 1.19.1. Not needed for builds or inference.
"""
from pathlib import Path
import math
import onnx
from onnx import helper as h, TensorProto as P

OUT = Path(__file__).resolve().parents[1] / "src/deformer"

def generate(name, batch, t, d, mlp):
    nodes, inputs, constants = [], [], []
    rows, heads = batch*t, d//64

    def op(kind, *xs, **attrs):
        y = f"v{len(nodes)}"
        nodes.append(h.make_node(kind, list(xs), [y], **attrs))
        return y

    def param(*shape):
        key = f"p{len(inputs)}"
        inputs.append(h.make_tensor_value_info(key, P.FLOAT, [math.prod(shape)]))
        return reshape(key, *shape)

    def const(x):
        key = f"c{len(constants)}"
        tensor = h.make_tensor(key, P.INT64, [len(x)], x) if isinstance(x, tuple) else h.make_tensor(key, P.FLOAT, [], [x])
        constants.append(tensor)
        return key

    def reshape(x, *shape):
        return op("Reshape", x, const(shape))

    def norm(x):
        centered = op("Sub", x, op("ReduceMean", x, axes=[1]))
        return op("Add", op("Mul", rms(centered, 1, 1e-5), param(d)), param(d))

    def rms(x, axis, eps):
        power = op("ReduceMean", op("Mul", x, x), axes=[axis])
        return op("Div", x, op("Sqrt", op("Add", power, const(eps))))

    def linear(x, n, m):
        return op("Gemm", x, param(m,n), param(m), transB=1)

    x = param(rows,d)
    qkv = reshape(linear(norm(x),d,3*d),batch,t,3,heads,64)
    qs, ks = param(64), param(64)
    cs, sn = param(1,t,1,32), param(1,t,1,32)

    def part(x, i, axis):
        return op("Gather", x, const((i,)), axis=axis)

    def head(i):
        a = reshape(part(qkv,i,2),batch,t,heads,64)
        if i < 2:
            z = reshape(op("Mul",rms(a,3,1e-6),[qs,ks][i]),batch,t,heads,32,2)
            u,v = [reshape(part(z,j,4),batch,t,heads,32) for j in range(2)]
            real = op("Sub",op("Mul",u,cs),op("Mul",v,sn))
            imag = op("Add",op("Mul",v,cs),op("Mul",u,sn))
            a = op("Concat",*[reshape(r,batch,t,heads,32,1) for r in (real,imag)],axis=4)
            a = reshape(a,batch,t,heads,64)
        return op("Transpose", a, perm=[0,2,1,3])

    q,k,v = map(head, range(3))
    scores = op("MatMul",q,op("Transpose",k,perm=[0,1,3,2]))
    probs = op("Softmax",op("Mul",scores,const(0.125)),axis=3)
    joined = reshape(op("Transpose",op("MatMul",probs,v),perm=[0,2,1,3]),rows,d)
    y = op("Add", x, linear(joined,d,d))
    if mlp:
        z = linear(norm(y),d,4*d)
        erf = op("Erf", op("Mul",z,const(2**-0.5)))
        gelu = op("Mul",op("Mul",z,const(0.5)),op("Add",const(1.),erf))
        y = op("Add", y, linear(gelu,4*d,d))
    graph = h.make_graph(nodes,name,inputs,[h.make_tensor_value_info(y,P.FLOAT,[rows,d])],constants)
    model = h.make_model(graph,opset_imports=[h.make_opsetid("",17)],ir_version=9)
    onnx.checker.check_model(model,full_check=True)
    onnx.save(model, OUT / (name+".onnx"))

if __name__ == "__main__":
    generate("time",2,2088,768,False)
    generate("freq",2,2232,768,True)
    generate("fusion0",16,348,768,True)
    generate("fusion1",16,348,256,True)
