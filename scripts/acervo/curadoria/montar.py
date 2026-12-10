#!/usr/bin/env python3
"""Monta lista.json e a pasta de entrada da curadoria-acervo a partir dos originais baixados.

Uso: python3 -I montar.py <baixados> <saida_curadoria_entrada> [--lado-mapas 1024|2048] [--sem-objetos-acima N]
Gera <saida>/lista.json e <saida>/entrada/<id com __>/... e <saida>/relatorio_montagem.json.
"""
import argparse
import io
import json
import os
import struct
import sys
import zipfile

from PIL import Image

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import selecao  # noqa: E402

Image.MAX_IMAGE_PIXELS = 80_000_000
OBJETO_MAX = 3 * 1024 * 1024
EXT_GLTF_ACEITAS = {"KHR_materials_emissive_strength", "KHR_texture_transform", "KHR_materials_transmission",
                    "KHR_materials_ior", "KHR_materials_specular", "KHR_materials_clearcoat", "KHR_materials_sheen",
                    "KHR_materials_volume"}

ap = argparse.ArgumentParser()
ap.add_argument("baixados")
ap.add_argument("saida")
ap.add_argument("--lado-mapas", type=int, default=2048)
ap.add_argument("--lado-cor", type=int, default=2048)
ap.add_argument("--sem-objetos", action="store_true")
args = ap.parse_args()

B = os.path.abspath(args.baixados)
S = os.path.abspath(args.saida)
ENT = os.path.join(S, "entrada")
os.makedirs(ENT, exist_ok=True)
relatorio = {"materiais": [], "ceus": [], "objetos": [], "fora": []}


def meta(id_):
    p = os.path.join(B, "meta", id_.replace("/", "__") + ".json")
    return json.load(open(p)) if os.path.exists(p) else None


def pasta_ent(id_):
    p = os.path.join(ENT, id_.replace("/", "__"))
    os.makedirs(p, exist_ok=True)
    return p


def gravar_mapa(dados, destino_sem_ext, lado):
    """Reduz (nunca amplia) para `lado` no lado maior. Se já cabe, copia o JPEG original sem mexer."""
    img = Image.open(io.BytesIO(dados))
    img.load()
    if max(img.size) <= lado:
        open(destino_sem_ext + ".jpg", "wb").write(dados)
        return False
    if img.mode not in ("RGB", "L"):
        img = img.convert("RGB")
    f = lado / max(img.size)
    img = img.resize((max(1, round(img.width * f)), max(1, round(img.height * f))), Image.LANCZOS)
    img.save(destino_sem_ext + ".png", optimize=False)
    return True


def autores_ph(info):
    return ", ".join(info.get("authors", {}).keys()) or "Poly Haven"


def item_base(id_, nome, categoria, fonte, url, autor, obtido_em):
    return {"id": id_, "revisao": 1, "nome": nome, "categoria": categoria, "fonte": fonte, "url": url,
            "autor": autor, "licenca": "CC0-1.0", "obtido_em": obtido_em}


itens = []

# ---- céus
for pid, nome in selecao.CEUS_PH:
    id_ = f"polyhaven/{pid}"
    m = meta(id_)
    if not m:
        relatorio["fora"].append([id_, "não baixado"])
        continue
    p = pasta_ent(id_)
    if pid == "quarry_01":
        # Mantém a revisão 1: a mesma cópia 1K do céu embutido em crates/vista3d/ativos (o teste do manifesto confere).
        origem = os.environ.get("QUARRY_1K")
        if not origem:
            sys.exit("defina QUARRY_1K com o caminho de crates/vista3d/ativos/quarry_01_1k.hdr")
        it = item_base(id_, nome, "ceu", "Poly Haven", f"https://polyhaven.com/a/{pid}", "Poly Haven", "2026-12-05")
        it["alterado_extra"] = "cópia de 1K (1024 x 512) obtida do repositório mrdoob/three.js; a mesma do céu embutido na vista 3D"
    else:
        origem = os.path.join(B, "polyhaven", pid, "ceu.hdr")
        it = item_base(id_, nome, "ceu", "Poly Haven", f"https://polyhaven.com/a/{pid}", autores_ph(m["info"]), m["obtido_em"])
        it["alterado_extra"] = "versão 2K (2048 x 1024) baixada pela API oficial da Poly Haven"
    open(os.path.join(p, "ceu.hdr"), "wb").write(open(origem, "rb").read())
    itens.append(it)
    relatorio["ceus"].append(id_)


# ---- materiais
def material(id_, cat, nome, fonte, url, autor, obtido_em, mapas, tamanho_mm, nota_tamanho):
    p = pasta_ent(id_)
    reduzidos = []
    for papel, dados in mapas.items():
        lado = args.lado_cor if papel == "cor" else args.lado_mapas
        if gravar_mapa(dados, os.path.join(p, papel), lado):
            reduzidos.append(papel)
    it = item_base(id_, nome, cat, fonte, url, autor, obtido_em)
    it["tamanho_mm"] = [round(tamanho_mm[0], 1), round(tamanho_mm[1], 1)]
    extras = []
    if args.lado_mapas < 2048 and any(x in reduzidos for x in ("relevo", "rugosidade")):
        extras.append(f"relevo e rugosidade reduzidos para {args.lado_mapas} px antes da curadoria")
    if nota_tamanho:
        extras.append(nota_tamanho)
    if extras:
        it["alterado_extra"] = "; ".join(extras)
    itens.append(it)
    relatorio["materiais"].append([id_, sorted(mapas)])


for pid, cat, nome in selecao.MATERIAIS_PH:
    id_ = f"polyhaven/{pid}"
    m = meta(id_)
    if not m:
        relatorio["fora"].append([id_, "não baixado"])
        continue
    mapas = {}
    for papel in ("cor", "relevo", "rugosidade"):
        f = os.path.join(B, "polyhaven", pid, papel + ".jpg")
        if os.path.exists(f):
            mapas[papel] = open(f, "rb").read()
    dims = m["info"].get("dimensions")
    nota = None
    if not dims or min(dims) <= 0:
        d = selecao.TAMANHO_PADRAO_MM[cat]
        dims = [d, d]
        nota = "tamanho físico estimado pela categoria (a fonte não informa)"
    material(id_, cat, nome, "Poly Haven", f"https://polyhaven.com/a/{pid}", autores_ph(m["info"]), m["obtido_em"],
             mapas, dims, nota)

for aid, cat, nome in selecao.MATERIAIS_ACG:
    id_ = f"ambientcg/{aid}"
    m = meta(id_)
    if not m:
        relatorio["fora"].append([id_, "não baixado"])
        continue
    z = zipfile.ZipFile(os.path.join(B, "ambientcg", aid, f"{aid}_2K-JPG.zip"))
    nomes = {n.rsplit("_", 1)[-1].rsplit(".", 1)[0]: n for n in z.namelist() if n.lower().endswith(".jpg")}
    mapas = {}
    for chave, papel in (("Color", "cor"), ("NormalGL", "relevo"), ("Roughness", "rugosidade")):
        if chave in nomes:
            mapas[papel] = z.read(nomes[chave])
    if "cor" not in mapas:
        relatorio["fora"].append([id_, "zip sem Color"])
        continue
    dx, dy = m["info"].get("dimensionX") or 0, m["info"].get("dimensionY") or 0
    nota = None
    if dx > 0 and dy > 0:
        dims = [dx * 10.0, dy * 10.0]
    elif dx > 0:
        dims = [dx * 10.0, dx * 10.0]
        nota = "altura assumida igual à largura (a fonte só informa a largura)"
    else:
        d = selecao.TAMANHO_PADRAO_MM[cat]
        dims = [d, d]
        nota = "tamanho físico estimado pela categoria (a fonte não informa)"
    material(id_, cat, nome, "ambientCG", f"https://ambientcg.com/a/{aid}", "ambientCG", m["obtido_em"], mapas, dims, nota)


# ---- objetos (glTF 1K da Poly Haven empacotado em GLB)
def empacotar_glb(pasta, nome_gltf, qualidade, lado):
    g = json.load(open(os.path.join(pasta, nome_gltf), encoding="utf-8"))
    req = set(g.get("extensionsRequired", []))
    if req - EXT_GLTF_ACEITAS:
        raise RuntimeError(f"extensões exigidas não aceitas: {sorted(req - EXT_GLTF_ACEITAS)}")
    blob = bytearray()

    def anexar(dados):
        while len(blob) % 4:
            blob.append(0)
        ini = len(blob)
        blob.extend(dados)
        return ini

    def arquivo_seguro(uri):
        if uri.startswith("data:") or "\\" in uri:
            raise RuntimeError(f"uri não aceita: {uri!r}")
        destino = os.path.normpath(os.path.join(pasta, uri))
        if os.path.isabs(uri) or not destino.startswith(pasta + os.sep):
            raise RuntimeError(f"uri fora da pasta do glTF: {uri!r}")
        return open(destino, "rb").read()

    inicio_buffer = []
    for b in g.get("buffers", []):
        dados = arquivo_seguro(b["uri"])
        inicio_buffer.append(anexar(dados))
    for bv in g.get("bufferViews", []):
        bv["byteOffset"] = bv.get("byteOffset", 0) + inicio_buffer[bv["buffer"]]
        bv["buffer"] = 0
    alterou = False
    tem_png = [False]
    for im in g.get("images", []):
        dados = arquivo_seguro(im.pop("uri"))
        img = Image.open(io.BytesIO(dados))
        img.load()
        precisa = max(img.size) > lado or qualidade is not None
        if precisa:
            if max(img.size) > lado:
                f = lado / max(img.size)
                img = img.resize((round(img.width * f), round(img.height * f)), Image.LANCZOS)
            com_alfa = img.mode in ("RGBA", "LA") or (img.mode == "P" and "transparency" in img.info)
            if com_alfa:
                tem_png[0] = True
            out = io.BytesIO()
            if com_alfa:
                img.save(out, "PNG", optimize=True)
                mime = "image/png"
            else:
                img.convert("RGB").save(out, "JPEG", quality=qualidade or 90)
                mime = "image/jpeg"
            dados = out.getvalue()
            alterou = True
        else:
            mime = "image/png" if dados[:8] == b"\x89PNG\r\n\x1a\n" else "image/jpeg"
        ini = anexar(dados)
        g.setdefault("bufferViews", []).append({"buffer": 0, "byteOffset": ini, "byteLength": len(dados)})
        im["bufferView"] = len(g["bufferViews"]) - 1
        im["mimeType"] = mime
    while len(blob) % 4:
        blob.append(0)
    g["buffers"] = [{"byteLength": len(blob)}]
    js = json.dumps(g, separators=(",", ":"), ensure_ascii=False).encode("utf-8")
    while len(js) % 4:
        js += b" "
    total = 12 + 8 + len(js) + 8 + len(blob)
    out = struct.pack("<4sII", b"glTF", 2, total) + struct.pack("<I4s", len(js), b"JSON") + js
    out += struct.pack("<I4s", len(blob), b"BIN\x00") + bytes(blob)
    return out, (alterou, tem_png[0])


if not args.sem_objetos:
    for pid, nome in selecao.OBJETOS_PH:
        id_ = f"polyhaven/{pid}"
        m = meta(id_)
        if not m:
            relatorio["fora"].append([id_, "não baixado"])
            continue
        pasta = os.path.join(B, "polyhaven", pid, "gltf")
        glb = None
        nota = None
        try:
            for qual, lado, txt in ((None, 1024, None), (85, 1024, "texturas regravadas em JPEG 85"),
                                    (80, 512, "texturas reduzidas para 512 px (JPEG 80)")):
                dados, (alterou, tem_png) = empacotar_glb(pasta, m["gltf_nome"], qual, lado)
                if len(dados) <= OBJETO_MAX:
                    if alterou and txt is None:
                        txt = f"texturas acima de {lado} px reduzidas para {lado} px (JPEG 90)"
                    if alterou and tem_png:
                        txt += "; texturas com transparência mantidas em PNG"
                    glb, nota = dados, txt
                    break
        except Exception as e:  # noqa: BLE001
            relatorio["fora"].append([id_, f"erro ao empacotar: {e}"])
            continue
        if glb is None:
            relatorio["fora"].append([id_, f"acima de 3 MiB mesmo com texturas de 512 px ({len(dados)} bytes)"])
            continue
        p = pasta_ent(id_)
        open(os.path.join(p, "objeto.glb"), "wb").write(glb)
        it = item_base(id_, nome, "objeto", "Poly Haven", f"https://polyhaven.com/a/{pid}", autores_ph(m["info"]),
                       m["obtido_em"])
        extra = "glTF 1K da API oficial empacotado em GLB (malha sem mudança)"
        if nota:
            extra += "; " + nota
        it["alterado_extra"] = extra
        itens.append(it)
        relatorio["objetos"].append([id_, len(glb)])

# ---- valores físicos
m = meta("physicallybased/materiais")
if m:
    p = pasta_ent("physicallybased/materiais")
    open(os.path.join(p, "valores.json"), "wb").write(open(os.path.join(B, "physicallybased", "materials.json"), "rb").read())
    it = item_base("physicallybased/materiais", "Valores físicos de materiais", "valores", "Physically Based",
                   "https://physicallybased.info", "Anton Palmqvist (Physically Based)", m["obtido_em"])
    it["alterado_extra"] = "resposta da API oficial (api.physicallybased.info/materials) gravada sem mudança"
    itens.append(it)

json.dump({"versao": "acervo-v1", "itens": itens}, open(os.path.join(S, "lista.json"), "w", encoding="utf-8"),
          ensure_ascii=False, indent=1)
json.dump(relatorio, open(os.path.join(S, "relatorio_montagem.json"), "w", encoding="utf-8"), ensure_ascii=False, indent=1)
print("itens:", len(itens), "materiais:", len(relatorio["materiais"]), "céus:", len(relatorio["ceus"]),
      "objetos:", len(relatorio["objetos"]), "fora:", len(relatorio["fora"]))
for f in relatorio["fora"]:
    print("  fora:", f)
