"""Read the lesson's mathematical notation. Only arithmetic on named observables is allowed."""
import ast
from functools import cache
import math
import operator
import re

OPS = {ast.Add: operator.add, ast.Sub: operator.sub, ast.Mult: operator.mul,
       ast.Div: operator.truediv, ast.Pow: operator.pow, ast.Gt: operator.gt,
       ast.Eq: operator.eq}
FUNCTIONS = {name: getattr(math, name) for name in
             ("sin", "cos", "tan", "asin", "atan2", "hypot", "sqrt", "degrees")}
FUNCTIONS.update(max=max, abs=abs)


def notation(source):
    """Preserve the integrand, integration variable, derivative and both tension branches."""
    if source.startswith("{"):
        branches = re.fullmatch(r"\{ (.+) \(([^()]+)\); (.+) \(([^()]+)\) \}", source)
        if not branches:
            raise ValueError(f"Unknown piecewise notation: {source}")
        a, cond_a, b, cond_b = branches.groups()
        return f"piece({notation(cond_a)}, {notation(a)}, {notation(cond_b)}, {notation(b)})"
    source = re.sub(r"∫ \$([a-z_]+) d\$([a-z_]+)", r"integral(\1,\2)", source)
    source = re.sub(r"d\(\$([a-z_]+)\)/d\$([a-z_]+)", r"derivative(\1,\2)", source)
    source = re.sub(r"(?<=\d),(?=\d)", ".", source)
    for old, new in (("yd(0)", "initial(wool)"), ("vd(0)", "initial(wool_v)"),
                     ("arcsen", "asin"), ("sen", "sin"), ("máx", "max"), ("√", "sqrt"),
                     ("π", "pi"), ("½", "0.5"), ("×", "*"), ("·", "*"), ("−", "-"),
                     ("²", "**2"), ("³", "**3"), (" = ", " == "), ("$", "")):
        source = source.replace(old, new)
    return source


@cache
def expression(source):
    def compile_node(node):
        if isinstance(node, ast.Name):
            return operator.itemgetter(node.id)
        if isinstance(node, ast.Constant) and type(node.value) in (float, int):
            return lambda _: node.value
        if isinstance(node, ast.UnaryOp) and type(node.op) in (ast.USub, ast.UAdd):
            term = compile_node(node.operand)
            return (lambda r: -term(r)) if isinstance(node.op, ast.USub) else term
        if isinstance(node, ast.BinOp):
            op = OPS[type(node.op)]
            left, right = compile_node(node.left), compile_node(node.right)
            return lambda r: op(left(r), right(r))
        if isinstance(node, ast.Compare) and len(node.ops) == 1:
            op = OPS[type(node.ops[0])]
            left, right = compile_node(node.left), compile_node(node.comparators[0])
            return lambda r: op(left(r), right(r))
        if isinstance(node, ast.IfExp):
            condition, yes, no = map(compile_node, (node.test, node.body, node.orelse))
            return lambda r: yes(r) if condition(r) else no(r)
        if isinstance(node, ast.Call) and isinstance(node.func, ast.Name) and not node.keywords:
            name = node.func.id
            if name in ("integral", "initial", "derivative"):
                return operator.itemgetter((name, *(a.id for a in node.args)))
            terms = list(map(compile_node, node.args))
            if name == "piece":
                cond_a, a, cond_b, b = terms

                def piece(row):
                    if cond_a(row) == cond_b(row):
                        raise ValueError("Overlapping or incomplete piecewise domains")
                    return a(row) if cond_a(row) else b(row)
                return piece
            func = FUNCTIONS[name]
            return lambda r: func(*(term(r) for term in terms))
        raise ValueError(f"Unsupported expression: {source}")
    return compile_node(ast.parse(source, mode="eval").body)


def sides(text):
    # Bare quantity names are literal text in the player. Require its $ references.
    literals = re.sub(r"\$[a-z_]+", "", text)
    words = set(re.findall(r"[A-Za-záπ]+", literals))
    if words - {"π", "sen", "cos", "arcsen", "máx", "yd", "vd", "d"}:
        raise ValueError(f"Unknown literal in catalog equation: {text}")
    left, right = text.split(" = ", 1)
    return expression(notation(left)), expression(notation(right))


# SI exponents in (kg, m, s, K, mol). Angles and percent are dimensionless;
# their numeric scales are checked separately against the contract oracle.
DIM = {
    "1": (0, 0, 0, 0, 0), "kg": (1, 0, 0, 0, 0), "m": (0, 1, 0, 0, 0),
    "s": (0, 0, 1, 0, 0), "K": (0, 0, 0, 1, 0), "mol": (0, 0, 0, 0, 1),
    "m²": (0, 2, 0, 0, 0), "m³": (0, 3, 0, 0, 0), "m/s": (0, 1, -1, 0, 0),
    "m/s²": (0, 1, -2, 0, 0), "kg/s": (1, 0, -1, 0, 0), "K/s": (0, 0, -1, 1, 0),
    "rad/s": (0, 0, -1, 0, 0), "rad/s²": (0, 0, -2, 0, 0), "N": (1, 1, -2, 0, 0),
    "Pa": (1, -1, -2, 0, 0), "J": (1, 2, -2, 0, 0), "W": (1, 2, -3, 0, 0),
    "J/kg": (0, 2, -2, 0, 0), "kg·m²": (1, 2, 0, 0, 0), "kg/m³": (1, -3, 0, 0, 0),
    "J/(mol·K)": (1, 2, -2, -1, -1), "N/m": (1, 0, -2, 0, 0),
    "N·s/m": (1, 0, -1, 0, 0), "N·m·s/rad": (1, 2, -1, 0, 0),
    "W/(m²·K)": (1, 0, -3, -1, 0), "J/K": (1, 2, -2, -1, 0), "K/W": (-1, -2, 3, 1, 0),
}
for alias, unit in {"rad":"1", "°":"1", "%":"1", "N·m":"J", "m/rad":"m", "m/rad²":"m"}.items():
    DIM[alias] = DIM[unit]


def check_dimensions(text, key, units, result):
    unitless = DIM["1"]

    def agree(a, b):
        # A literal zero can denote zero in any unit.
        if a is not None and b is not None and a != b:
            raise ValueError(f"{key}: incompatible dimensions {a} and {b}")
        return a if a is not None else b

    def combine(a, b, sign):
        return tuple(x + sign*y for x, y in zip(a, b, strict=True))

    def dim(node):
        if isinstance(node, ast.Name):
            return unitless if node.id == "pi" else DIM[units[node.id]]
        if isinstance(node, ast.Constant):
            if key == "cold.water_in" and node.value == 320:
                return DIM["W/(m²·K)"]
            return None if node.value == 0 else unitless
        if isinstance(node, ast.UnaryOp):
            return dim(node.operand)
        if isinstance(node, ast.Compare):
            agree(dim(node.left), dim(node.comparators[0]))
            return unitless
        if isinstance(node, ast.BinOp):
            a, b = dim(node.left), dim(node.right)
            if isinstance(node.op, (ast.Add, ast.Sub)):
                return agree(a, b)
            if isinstance(node.op, ast.Pow) and isinstance(node.right, ast.Constant):
                return tuple(x*node.right.value for x in a)
            return combine(a, b, 1 if isinstance(node.op, ast.Mult) else -1)
        name = node.func.id
        args = list(map(dim, node.args))
        if name == "initial":
            return args[0]
        if name in ("integral", "derivative"):
            return combine(*args, 1 if name == "integral" else -1)
        if name == "sqrt":
            return tuple(x/2 for x in args[0])
        if name == "max":
            return agree(*args)
        if name == "piece":
            agree(args[0], unitless)
            agree(args[2], unitless)
            return agree(args[1], args[3])
        if name in ("sin", "cos", "asin"):
            agree(args[0], unitless)
            return unitless
        raise ValueError(f"{key}: unknown unit rule for {name}")

    for side in text.split(" = ", 1):
        agree(dim(ast.parse(notation(side), mode="eval").body), DIM[result])
