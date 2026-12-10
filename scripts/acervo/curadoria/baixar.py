#!/usr/bin/env python3
"""Baixa os originais do acervo-v1 pelas vias oficiais (API Poly Haven, API/downloads ambientCG, API Physically Based).

Uso: python3 -I baixar.py <pasta_baixados>
Confere md5 e tamanho (Poly Haven) e tamanho (ambientCG) de cada arquivo. Grava metadados em <pasta>/meta/.
"""
import hashlib
import json
import os
import sys
import time
import urllib.parse
import urllib.request
from concurrent.futures import ThreadPoolExecutor

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import selecao  # noqa: E402

UA = "AxiordosArq-curadoria/1.0"
BASE = os.path.abspath(sys.argv[1])
META = os.path.join(BASE, "meta")
os.makedirs(META, exist_ok=True)


def pegar(url, tentativas=4):
    for n in range(tentativas):
        try:
            req = urllib.request.Request(url, headers={"User-Agent": UA})
            with urllib.request.urlopen(req, timeout=120) as r:
                return r.read()
        except Exception as e:  # noqa: BLE001
            if n == tentativas - 1:
                raise RuntimeError(f"{url}: {e}")
            time.sleep(2 ** n)


def pegar_json(url):
    return json.loads(pegar(url))


def confere(dados, tamanho, md5):
    return (tamanho is None or len(dados) == tamanho) and (md5 is None or hashlib.md5(dados).hexdigest() == md5)


def gravar_atomico(destino, dados):
    os.makedirs(os.path.dirname(destino), exist_ok=True)
    tmp = destino + ".parcial"
    with open(tmp, "wb") as f:
        f.write(dados)
    os.replace(tmp, destino)


def baixar_para(url, destino, tamanho=None, md5=None):
    dados = None
    if os.path.exists(destino):
        dados = open(destino, "rb").read()
        if not confere(dados, tamanho, md5):
            os.remove(destino)  # cópia antiga corrompida: baixa de novo
            dados = None
    if dados is None:
        dados = pegar(url)
    if tamanho is not None and len(dados) != tamanho:
        raise RuntimeError(f"{url}: tamanho {len(dados)} != {tamanho}")
    if md5 is not None and hashlib.md5(dados).hexdigest() != md5:
        raise RuntimeError(f"{url}: md5 não bate")
    if not os.path.exists(destino):
        gravar_atomico(destino, dados)
    return {"url": url, "bytes": len(dados), "sha256": hashlib.sha256(dados).hexdigest(), "md5_fonte": md5}


def info_ph(pid):
    return pegar_json(f"https://api.polyhaven.com/info/{pid}"), pegar_json(f"https://api.polyhaven.com/files/{pid}")


def ceu_ph(item):
    pid, nome = item
    info, files = info_ph(pid)
    f = files["hdri"]["2k"]["hdr"]
    pasta = os.path.join(BASE, "polyhaven", pid)
    reg = baixar_para(f["url"], os.path.join(pasta, "ceu.hdr"), f["size"], f["md5"])
    return {"id": f"polyhaven/{pid}", "tipo": "ceu", "nome": nome, "info": info, "arquivos": {"ceu": reg}}


def material_ph(item):
    pid, cat, nome = item
    info, files = info_ph(pid)
    pasta = os.path.join(BASE, "polyhaven", pid)
    arquivos = {}
    cor = "Diffuse" if "Diffuse" in files else next((k for k in sorted(files) if k.startswith("col")), "Diffuse")
    for chave, papel in ((cor, "cor"), ("nor_gl", "relevo"), ("Rough", "rugosidade")):
        if chave in files and "2k" in files[chave] and "jpg" in files[chave]["2k"]:
            f = files[chave]["2k"]["jpg"]
            arquivos[papel] = baixar_para(f["url"], os.path.join(pasta, papel + ".jpg"), f["size"], f["md5"])
    if "cor" not in arquivos:
        raise RuntimeError(f"{pid}: sem Diffuse 2k jpg")
    return {"id": f"polyhaven/{pid}", "tipo": "material", "categoria": cat, "nome": nome, "info": info,
            "arquivos": arquivos}


def objeto_ph(item):
    pid, nome = item
    info, files = info_ph(pid)
    g = files["gltf"]["1k"]["gltf"]
    pasta = os.path.join(BASE, "polyhaven", pid, "gltf")
    arquivos = {"gltf": baixar_para(g["url"], os.path.join(pasta, os.path.basename(urllib.parse.urlparse(g["url"]).path)),
                                    g["size"], g["md5"])}
    for rel, f in g.get("include", {}).items():
        destino = os.path.normpath(os.path.join(pasta, rel))
        if not destino.startswith(pasta + os.sep):
            raise RuntimeError(f"{pid}: caminho suspeito {rel}")
        arquivos[rel] = baixar_para(f["url"], destino, f["size"], f["md5"])
    return {"id": f"polyhaven/{pid}", "tipo": "objeto", "nome": nome, "info": info, "arquivos": arquivos,
            "gltf_nome": os.path.basename(urllib.parse.urlparse(g["url"]).path)}


def material_acg(item):
    aid, cat, nome = item
    q = pegar_json(f"https://ambientcg.com/api/v2/full_json?id={aid}&include=downloadData,dimensionsData,tagData,displayData")
    a = q["foundAssets"][0]
    downloads = a["downloadFolders"]["default"]["downloadFiletypeCategories"]["zip"]["downloads"]
    d = next(x for x in downloads if x["attribute"] == "2K-JPG")
    pasta = os.path.join(BASE, "ambientcg", aid)
    reg = baixar_para(d["fullDownloadPath"], os.path.join(pasta, f"{aid}_2K-JPG.zip"), d["size"])
    a.pop("downloadFolders", None)
    return {"id": f"ambientcg/{aid}", "tipo": "material", "categoria": cat, "nome": nome, "info": a,
            "arquivos": {"zip": reg}}


def valores_pb():
    url = "https://api.physicallybased.info/materials"
    pasta = os.path.join(BASE, "physicallybased")
    reg = baixar_para(url, os.path.join(pasta, "materials.json"))
    return {"id": "physicallybased/materiais", "tipo": "valores", "arquivos": {"valores": reg}}


def main():
    tarefas = [(ceu_ph, x) for x in selecao.CEUS_PH]
    tarefas += [(material_ph, x) for x in selecao.MATERIAIS_PH]
    tarefas += [(material_acg, x) for x in selecao.MATERIAIS_ACG]
    tarefas += [(objeto_ph, x) for x in selecao.OBJETOS_PH]
    erros = []

    def rodar(t):
        f, x = t
        try:
            r = f(x)
            r["obtido_em"] = time.strftime("%Y-%m-%d", time.gmtime())
            gravar_atomico(os.path.join(META, r["id"].replace("/", "__") + ".json"),
                          json.dumps(r, ensure_ascii=False, indent=1).encode("utf-8"))
            print("ok", r["id"], flush=True)
        except Exception as e:  # noqa: BLE001
            erros.append(f"{x[0]}: {e}")
            print("ERRO", x[0], e, flush=True)

    with ThreadPoolExecutor(4) as ex:
        list(ex.map(rodar, tarefas))
    r = valores_pb()
    r["obtido_em"] = time.strftime("%Y-%m-%d", time.gmtime())
    gravar_atomico(os.path.join(META, "physicallybased__materiais.json"),
                   json.dumps(r, ensure_ascii=False, indent=1).encode("utf-8"))
    print("ok physicallybased")
    print("ERROS:", len(erros))
    for e in erros:
        print("  ", e)


main()
