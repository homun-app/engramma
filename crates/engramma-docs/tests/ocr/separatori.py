"""Experimental single-table regions. No access to expected values."""

import itertools

import cv2
import numpy as np


def axes(mask):
    # One coordinate per long ruling, preserving breaks for colspan.
    v = cv2.morphologyEx(
        mask, cv2.MORPH_OPEN, np.ones((max(24, len(mask) // 6), 1), np.uint8)
    )
    indices = np.flatnonzero(np.count_nonzero(v, axis=0) > len(mask) * 0.25)
    return [
        int(np.median(g))
        for g in np.split(indices, np.where(np.diff(indices) > 1)[0] + 1)
        if g.size
    ], v


def visual(image):
    mask = cv2.inRange(image, 0, 204)
    contours = cv2.findContours(mask, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_SIMPLE)[0]
    if not contours:
        return
    c = max(contours, key=cv2.contourArea)
    quad = cv2.approxPolyDP(c, 0.015 * cv2.arcLength(c, True), True)
    if (
        len(quad) != 4
        or not cv2.isContourConvex(quad)
        or cv2.contourArea(c) < mask.size * 0.06
    ):
        return
    p = quad.reshape(4, 2)
    p = np.roll(p, -p.sum(axis=1).argmin(), axis=0)
    if p[1, 0] < p[-1, 0]:
        p = p[[0, 3, 2, 1]]
    w, h = np.linalg.norm(np.diff(p, axis=0), axis=1)[:2].astype(int)
    dst = np.float32([[6, 6], [w + 6, 6], [w + 6, h + 6], [6, h + 6]])
    matrix = cv2.getPerspectiveTransform(np.float32(p), dst)
    rect = cv2.warpPerspective(mask, matrix, (w + 13, h + 13))
    xs, vertical = axes(rect)
    ys, _ = axes(rect.T)
    if min(len(xs), len(ys)) < 3:
        return
    spans = []
    for r, (a, b) in enumerate(itertools.pairwise(ys)):
        for j, x in enumerate(xs[1:-1], 1):
            if (
                np.count_nonzero(vertical[a:b, max(0, x - 3) : x + 4].any(axis=1))
                < (b - a) * 0.5
            ):
                spans.append((r, j))
    return xs, ys, spans, matrix, 1


def transformer(audit=None, detect=False):
    import onnxruntime as rt

    options = rt.SessionOptions()
    options.intra_op_num_threads = options.inter_op_num_threads = 1
    session = rt.InferenceSession(
        "detection.onnx" if detect else "structure.onnx",
        options,
        providers=["CPUExecutionProvider"],
    )

    def infer(image):
        h, w = image.shape
        scale = min(800 / min(h, w), (800 if detect else 1000) / max(h, w))
        rgb = cv2.resize(image, (int(w * scale), int(h * scale)))[:, :, None] / 255.0
        data = (rgb - [0.485, 0.456, 0.406]) / [0.229, 0.224, 0.225]
        tensor = data.transpose(2, 0, 1)[None].astype("f")
        logits, boxes = session.run(None, {"pixel_values": tensor})
        if audit:
            logits, boxes = audit(tensor, logits, boxes)
        prob = np.exp(logits[0] - logits[0].max(axis=1, keepdims=True))
        prob /= prob.sum(axis=1, keepdims=True)

        if detect:
            return sorted(
                np.clip([x - a / 2, y - b / 2, x + a / 2, y + b / 2], 0, 1).tolist()
                for (x, y, a, b), s in zip(boxes[0], prob)
                if s[0] > 0.5
            )

        def intervals(label, axis):
            vals = sorted(
                (b[axis], b[axis + 2]) for b, s in zip(boxes[0], prob) if s[label] > 0.5
            )
            return [(x - d / 2, x + d / 2) for x, d in vals]

        def edges(parts, size):
            return (
                np.array(
                    [
                        parts[0][0],
                        *[(a[1] + b[0]) / 2 for a, b in itertools.pairwise(parts)],
                        parts[-1][1],
                    ]
                )
                * size
            )

        cols, rows = intervals(1, 0), intervals(2, 1)
        if min(len(cols), len(rows)) < 2:
            return
        xs, ys = edges(cols, w), edges(rows, h)
        spans = [
            (r, j)
            for r, (a, b) in enumerate(rows)
            for j, x in enumerate(xs[1:-1], 1)
            if any(
                s[5] > 0.5
                and abs(cx - x / w) < dx / 2
                and abs(cy - (a + b) / 2) < dy / 2
                for (cx, cy, dx, dy), s in zip(boxes[0], prob)
            )
        ]
        heads = sum(
            any(lo < (a + b) / 2 < hi for lo, hi in intervals(3, 1)) for a, b in rows
        )
        return xs, ys, spans, np.eye(3), heads

    return infer


def reconstruct(image, lines, infer, fallback):
    img = cv2.imread(image, cv2.IMREAD_GRAYSCALE)
    return assemble(img, lines, infer, fallback)


def assemble(img, lines, infer, fallback, direct=False, region=None):
    h, w = img.shape
    tokens = [t for line in lines for t in line]
    if not tokens:
        return fallback, {}
    left = max(0, int(min(t[1] for t in tokens) * w) - 90)
    top = max(0, int(min(t[2] for t in tokens) * h) - 90)
    right = int(max(t[3] for t in tokens) * w) + 90
    bottom = int(max(t[4] for t in tokens) * h) + 90
    if region is not None:
        a, b, c, d = region
        left, top = max(0, int(a * w)), max(0, int(b * h))
        right, bottom = int(np.ceil(c * w)) + 1, int(np.ceil(d * h)) + 1
    if direct:
        result = infer(img[top:bottom, left:right], tokens, left, top, w, h)
        if result is not None:
            rows, heads, box, boxes = result
            return markdown(
                [["" if v in ("*", "^") else v for v in row] for row in rows], box
            ), dict(
                heads=heads,
                cellBoxes=boxes,
                spans=[
                    (i, j)
                    for i, row in enumerate(rows)
                    for j, v in enumerate(row)
                    if v == "*"
                ],
                vertical=[
                    (i, j)
                    for i, row in enumerate(rows)
                    for j, v in enumerate(row)
                    if v == "^"
                ],
            )
        grid = None
    else:
        grid = infer(
            img[top:bottom, left:right] if infer != visual else img[top:bottom]
        )
    if infer == visual:
        left = 0
    if grid is None:
        from diretto import structure

        return [structure([line], 0)[0] for line in lines], {}
    xs, ys, spans, matrix, heads = grid
    matrix = matrix @ [[1, 0, -left], [0, 1, -top], [0, 0, 1]]
    cells = [[""] * (len(xs) - 1) for _ in ys[1:]]
    h, w = img.shape
    for line in lines:
        for text, l, t, r, b in line:
            x, y, z = matrix @ [(l + r) * w / 2, (t + b) * h / 2, 1]
            i, j = [
                int(np.clip(np.searchsorted(edges, v / z) - 1, 0, len(edges) - 2))
                for edges, v in [(ys, y), (xs, x)]
            ]
            while (i, j) in spans:
                j -= 1
            cells[i][j] = (cells[i][j] + " " + text).strip()
    corners = np.float32([[[x, y] for x in (xs[0], xs[-1]) for y in (ys[0], ys[-1])]])
    pts = cv2.perspectiveTransform(corners, np.linalg.inv(matrix))[0] / [w, h]
    box = np.clip(np.r_[pts.min(0), pts.max(0)], 0, 1).tolist()
    return markdown(cells, box), {"spans": spans, "heads": heads}


def markdown(cells, box):
    md = ["| " + " | ".join(row) + " |" for row in cells]
    md.insert(1, "| " + " | ".join(["---"] * len(cells[0])) + " |")
    return [("\n".join(md), box)]
