"""CPU-only table probes. No labels or expected text at inference."""

import xml.etree.ElementTree as ET
import cv2
import numpy as np


def session(name):
    import onnxruntime as rt

    opts = rt.SessionOptions()
    opts.intra_op_num_threads = opts.inter_op_num_threads = 1
    return rt.InferenceSession(name + ".onnx", opts, providers=["CPUExecutionProvider"])


def heron():
    model = session("heron")

    def detect(img):
        rgb = cv2.cvtColor(cv2.resize(img, (640, 640)), cv2.COLOR_GRAY2RGB)
        labels, boxes, scores = model.run(
            None,
            {
                "images": rgb.transpose(2, 0, 1)[None],
                "orig_target_sizes": np.array([[640, 640]], dtype=np.int64),
            },
        )
        return sorted(
            np.clip(b / 640, 0, 1).tolist()
            for label, b, s in zip(labels[0], boxes[0], scores[0])
            if label == 8 and s > 0.5
        )

    return detect


def decode(html):
    try:
        table = ET.fromstring("<table>" + html + "</table>")
    except ET.ParseError as exc:
        raise ValueError from exc
    rows = list(table.iter("tr"))
    slots = {}
    anchors = []
    for i, row in enumerate(rows):
        j = 0
        for cell in row.findall("td"):
            while (i, j) in slots:
                j += 1
            anchors.append((i, j))
            for r in range(i, i + int(cell.get("rowspan", 1))):
                for c in range(j, j + int(cell.get("colspan", 1))):
                    if r >= len(rows) or (r, c) in slots:
                        raise ValueError
                    slots[r, c] = "^" if r > i else "*" if c > j else ""
    width = 1 + max((c for r, c in slots), default=-1)
    if not width or len(slots) != width * len(rows):
        raise ValueError
    return (
        [[slots[i, j] for j in range(width)] for i in range(len(rows))],
        len(table.findall("thead/tr")),
        anchors,
    )


def restore(poly, side, left, top, w, h):
    points = (np.asarray(poly).reshape(4, 2) * side + [left, top]) / [w, h]
    return np.clip(np.r_[points.min(0), points.max(0)], 0, 1).tolist()


def slanet():
    model = session("sla")
    vocab = [
        "",
        "<thead>",
        "</thead>",
        "<tbody>",
        "</tbody>",
        "<tr>",
        "</tr>",
        "<td",
        ">",
        "</td>",
        *(f' {key}="{n}"' for key in ("colspan", "rowspan") for n in range(2, 21)),
        "<td></td>",
        "EOS",
    ]

    def infer(crop, tokens, left, top, w, h):
        ch, cw = crop.shape
        side = max(ch, cw)
        small = cv2.resize(
            crop, (max(1, int(cw * 488 / side)), max(1, int(ch * 488 / side)))
        )
        data = np.zeros((488, 488, 3), np.float32)
        data[: small.shape[0], : small.shape[1]] = (
            small[:, :, None] / 255 - [0.485, 0.456, 0.406]
        ) / [0.229, 0.224, 0.225]
        polygons, prob = model.run(None, {"x": data.transpose(2, 0, 1)[None]})
        html = ""
        boxes = []
        for poly, index in zip(polygons[0], prob[0].argmax(1), strict=True):
            tag = vocab[index]
            if tag == "EOS":
                break
            html += tag
            if tag.startswith("<td"):
                boxes.append(restore(poly, side, left, top, w, h))
        try:
            rows, heads, anchors = decode(html)
        except ValueError:
            return
        if len(anchors) != len(boxes) or min(len(rows), len(rows[0])) < 2:
            return
        for text, l, t, r, b in tokens:

            def distance(k):
                x, y, u, v = boxes[k]
                return ((l + r - x - u) * w) ** 2 + ((t + b - y - v) * h) ** 2

            i, j = anchors[min(range(len(boxes)), key=distance)]
            rows[i][j] = (rows[i][j] + " " + text).strip()
        extent = [f(col) for f, col in zip((min, min, max, max), zip(*boxes))]
        return rows, heads, extent, boxes

    return infer
