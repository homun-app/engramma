"""One item table per page, no discounts, taxes or additional charges."""
import re

HEADERS = [("Articolo", "Pezzi", "Prezzo", "Importo"),
           ("Descrizione", "Quantita", "Importo")]
LOW_SCORE = 70


def money(cents):
    return f"{cents // 100},{cents % 100:02d}"


def check(passages, scores=None):
    """No fixture values. Only associate confidence for unambiguous tokens."""
    alerts = []
    report = dict(alerts=alerts, table=None, total=None, sum=None, unit=None)

    def alert(kind, message):
        alerts.append(dict(kind=kind, message=message))

    def number(label, token, quantity=False):
        score = (scores or {}).get(token)
        if score is not None and score < LOW_SCORE:
            alert("confidence", f"{label} · «{token}» ha confidenza TSV {score:.1f}/100")
        if not re.fullmatch(r"[1-9][0-9]*" if quantity else r"[0-9]+,[0-9]{2}", token):
            alert("format", f"{label} · valore sospetto «{token or 'vuoto'}»")
            return None
        return int(token.replace(",", ""))

    tables = []
    totals = []
    for p in passages:
        cells = [tuple(c.strip() for c in line[1:-1].split("|"))
                 for line in p["text"].splitlines()
                 if line.startswith("|") and line.endswith("|") and "---" not in line]
        if cells:
            tables.append((p["id"], cells))
        for match in re.finditer(r"^Totale:?\s*(.*)$", p["text"], re.M):
            totals.append((p["id"], match[1].strip()))

    total = None
    if len(totals) == 1:
        report["total"], token = totals[0]
        if re.fullmatch(r"[0-9]+,[0-9]{2}", token):
            total = number("Totale", token)
    if total is None:
        alert("total", "Totale assente, ambiguo o illeggibile")

    if len(tables) != 1:
        alert("structure", "Tabella assente o frammentata")
        return report
    report["table"], (header, *rows) = tables[0]
    if header not in HEADERS or not rows:
        alert("structure", "Tabella incompleta o intestazione non riconosciuta")
        return report

    report["unit"] = len(header) == 4
    amounts = []
    for i, row in enumerate(rows, 1):
        if len(row) != len(header) or not row[0]:
            alert("structure", f"Riga {i} incompleta")
            continue
        name = row[0]
        qty = number(name+" · quantità", row[1], quantity=True)
        amount = number(name+" · importo", row[-1])
        if amount is not None:
            amounts.append(amount)
        if report["unit"]:
            price = number(name+" · prezzo", row[2])
            if None not in (qty, price, amount) and qty*price != amount:
                alert("product", f"{name} · {qty} × {row[2]} = {money(qty*price)}, importo letto {row[-1]}")
    if len(amounts) == len(rows) and total is not None:
        report["sum"] = money(sum(amounts))
        if sum(amounts) != total:
            alert("sum", f"Somma {report['sum']} diversa dal totale {money(total)}. "
                  "Possibili righe mancanti o valori errati.")
    return report
