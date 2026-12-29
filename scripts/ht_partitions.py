"""Extract checked HT partitions for Windows trials. Requires onnx==1.19.1."""
from hashlib import sha256
import json
from pathlib import Path
from zipfile import ZipFile

import onnx
from onnx import helper


def partition(model, label, signature):
    inputs, outputs = [
        [helper.make_tensor_value_info(*entry) for entry in side]
        for side in signature
    ]
    # Work backwards, stopping at explicit graph inputs. Some normalization
    # scalars and skip tensors pass through the decoder without modification.
    boundary = {v.name for v in inputs}
    needed = {v.name for v in outputs} - boundary
    nodes = []
    for node in reversed(model.graph.node):
        if needed.intersection(node.output):
            nodes.append(node)
            needed.difference_update(node.output)
            needed.update(k for k in node.input if k and k not in boundary)
    weights = [v for v in model.graph.initializer if v.name in needed]
    if needed != {v.name for v in weights}:
        raise ValueError(f"Missing inputs for {label}")
    graph = helper.make_graph(nodes[::-1], label, inputs, outputs, weights)
    result = helper.make_model(graph, opset_imports=model.opset_import, ir_version=model.ir_version)
    onnx.checker.check_model(result)
    return result.SerializeToString()


def extract(executable, dest):
    script = Path(__file__)
    signatures = json.loads(script.with_name("ht_shapes.json").read_text())
    engine = (script.parents[1] / "src" / "engine.rs").read_text(encoding="utf8")
    dest.mkdir(parents=True, exist_ok=True)
    with ZipFile(executable) as archive:
        for mode, parts in signatures.items():
            suffix = "6s_" if mode == "six" else ""
            data = archive.read(f"Models/htdemucs_{suffix}fp16weights.onnx")
            if sha256(data).hexdigest() not in engine:
                raise ValueError(f"Unrecognized source graph for {mode}")
            model = onnx.load_from_string(data)
            for label, signature in parts.items():
                blob = partition(model, label, signature)
                if sha256(blob).hexdigest() not in engine:
                    raise ValueError(f"Unexpected {mode} {label}. Use ONNX 1.19.1.")
                (dest / f"{mode}-{label}.onnx").write_bytes(blob)


if __name__ == "__main__":
    import sys
    extract(Path(sys.argv[1]), Path(sys.argv[2]))
