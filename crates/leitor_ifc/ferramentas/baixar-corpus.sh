#!/usr/bin/env bash
# Baixa o corpus público grande do leitor_ifc (os arquivos que não vão para o git) para target/corpus-ifc/.
#
# Origens (licença CC BY 4.0; atribuição em crates/leitor_ifc/tests/dados/publico/ATRIBUICAO.md):
#   - buildingSMART/Sample-Test-Files, commit 5030f652e85d3e679b392fcb38bfa3328d6d9f79 (raw.githubusercontent.com)
#   - buildingsmart-community/Community-Sample-Test-Files, commit e464f801719a0aa108cfcd8fd279f20cd91069ce
#     (media.githubusercontent.com, porque são arquivos Git LFS)
#
# Cada arquivo é conferido pelo sha256 fixado aqui antes de ir para o destino. Arquivo que já existe e confere é pulado.
# Uso: crates/leitor_ifc/ferramentas/baixar-corpus.sh
# Depois, para rodar os testes do corpus completo:
#   LEITOR_IFC_CORPUS=target/corpus-ifc cargo test -p leitor_ifc --test corpus_completo -- --ignored
set -euo pipefail

raiz="$(cd "$(dirname "$0")/../../.." && pwd)"
destino="$raiz/target/corpus-ifc"
mkdir -p "$destino"

if command -v sha256sum >/dev/null 2>&1; then
  sha256_de() { sha256sum "$1" | cut -d' ' -f1; }
else
  sha256_de() { shasum -a 256 "$1" | cut -d' ' -f1; }
fi

baixar() {
  local nome="$1" url="$2" esperado="$3"
  local alvo="$destino/$nome"
  if [ -f "$alvo" ] && [ "$(sha256_de "$alvo")" = "$esperado" ]; then
    echo "ok (já existe): $nome"
    return 0
  fi
  local temporario="$alvo.parcial"
  curl --fail --location --proto '=https' --tlsv1.2 --silent --show-error -o "$temporario" "$url"
  local obtido
  obtido="$(sha256_de "$temporario")"
  if [ "$obtido" != "$esperado" ]; then
    rm -f "$temporario"
    echo "ERRO: sha256 de $nome diferente do fixado (esperado $esperado, obtido $obtido)" >&2
    return 1
  fi
  mv "$temporario" "$alvo"
  echo "baixado: $nome"
}

baixar "ifc2x3-building-landscaping.ifc" "https://raw.githubusercontent.com/buildingSMART/Sample-Test-Files/5030f652e85d3e679b392fcb38bfa3328d6d9f79/IFC%202.3.0.1%20%28IFC%202x3%20TC1%29/Simple-Scene/Building-Landscaping.ifc" "5ca6782566f4a263fa742154f05ab6a30608835734fd8cbae38472f91ae8dbaf"
baixar "ifc2x3-infra-bridge.ifc" "https://raw.githubusercontent.com/buildingSMART/Sample-Test-Files/5030f652e85d3e679b392fcb38bfa3328d6d9f79/IFC%202.3.0.1%20%28IFC%202x3%20TC1%29/Simple-Scene/Infra-Bridge.ifc" "50e4aa79c42281b6410ea47da16750c78d24acb3913a90780d582ec3b01e50bd"
baixar "ifc2x3-infra-electrical.ifc" "https://raw.githubusercontent.com/buildingSMART/Sample-Test-Files/5030f652e85d3e679b392fcb38bfa3328d6d9f79/IFC%202.3.0.1%20%28IFC%202x3%20TC1%29/Simple-Scene/Infra-Electrical.ifc" "60b55dfa3513076df211e3232b4dee29fd1f361abc7908f7c87f47d3b5412e98"
baixar "ifc2x3-infra-landscaping.ifc" "https://raw.githubusercontent.com/buildingSMART/Sample-Test-Files/5030f652e85d3e679b392fcb38bfa3328d6d9f79/IFC%202.3.0.1%20%28IFC%202x3%20TC1%29/Simple-Scene/Infra-Landscaping.ifc" "4d868f360b99dfdeef3b79057bd5d3cd41071d959d46196b36297f80750396bc"
baixar "ifc2x3-infra-plumbing.ifc" "https://raw.githubusercontent.com/buildingSMART/Sample-Test-Files/5030f652e85d3e679b392fcb38bfa3328d6d9f79/IFC%202.3.0.1%20%28IFC%202x3%20TC1%29/Simple-Scene/Infra-Plumbing.ifc" "1724daf0cf0ca43797f44e2cdcd18d273c432afc6b411012cc9c1d382408d149"
baixar "ifc2x3-infra-rail.ifc" "https://raw.githubusercontent.com/buildingSMART/Sample-Test-Files/5030f652e85d3e679b392fcb38bfa3328d6d9f79/IFC%202.3.0.1%20%28IFC%202x3%20TC1%29/Simple-Scene/Infra-Rail.ifc" "8dc7c13ba9f5758a764c2322e4e585f29651b10eec69dd0be6701f191ebcf223"
baixar "ifc2x3-infra-road.ifc" "https://raw.githubusercontent.com/buildingSMART/Sample-Test-Files/5030f652e85d3e679b392fcb38bfa3328d6d9f79/IFC%202.3.0.1%20%28IFC%202x3%20TC1%29/Simple-Scene/Infra-Road.ifc" "45efd6b6d2a26daf17a3f83a331c780234faf0b73069f0410155ffa7ead222f4"
baixar "ifc4-building-landscaping.ifc" "https://raw.githubusercontent.com/buildingSMART/Sample-Test-Files/5030f652e85d3e679b392fcb38bfa3328d6d9f79/IFC%204.0.2.1%20%28IFC%204%20ADD2%20TC1%29/Simple-Scene/Building-Landscaping.ifc" "937dc9c0e013b0dbbf56dc0fa0dc435efe16a2234cd364af820d2cf1deaa3d7f"
baixar "ifc4-infra-bridge.ifc" "https://raw.githubusercontent.com/buildingSMART/Sample-Test-Files/5030f652e85d3e679b392fcb38bfa3328d6d9f79/IFC%204.0.2.1%20%28IFC%204%20ADD2%20TC1%29/Simple-Scene/Infra-Bridge.ifc" "6012bb5e0c33d9923d08fd04e561f0c2d897674a8f3066808494addcadae1276"
baixar "ifc4-infra-electrical.ifc" "https://raw.githubusercontent.com/buildingSMART/Sample-Test-Files/5030f652e85d3e679b392fcb38bfa3328d6d9f79/IFC%204.0.2.1%20%28IFC%204%20ADD2%20TC1%29/Simple-Scene/Infra-Electrical.ifc" "18ec714203238bc33ef767306cfcaa8209fcda186a8fe8ad2db7f204bc6b5a49"
baixar "ifc4-infra-landscaping.ifc" "https://raw.githubusercontent.com/buildingSMART/Sample-Test-Files/5030f652e85d3e679b392fcb38bfa3328d6d9f79/IFC%204.0.2.1%20%28IFC%204%20ADD2%20TC1%29/Simple-Scene/Infra-Landscaping.ifc" "aefdccddd57d9c73d7395b0caaface371e548b4dad08cca4f415b3e1c291396b"
baixar "ifc4-infra-plumbing.ifc" "https://raw.githubusercontent.com/buildingSMART/Sample-Test-Files/5030f652e85d3e679b392fcb38bfa3328d6d9f79/IFC%204.0.2.1%20%28IFC%204%20ADD2%20TC1%29/Simple-Scene/Infra-Plumbing.ifc" "f44c401de3bbc1b08d7717807b5add12a1c319f98b42a6c633a69fbcf61d83d1"
baixar "ifc4-infra-rail.ifc" "https://raw.githubusercontent.com/buildingSMART/Sample-Test-Files/5030f652e85d3e679b392fcb38bfa3328d6d9f79/IFC%204.0.2.1%20%28IFC%204%20ADD2%20TC1%29/Simple-Scene/Infra-Rail.ifc" "d284d418d19489a4cfecb4134ee1145d1bc3f3ee9148da3919a4e741e3e63ef0"
baixar "ifc4-infra-road.ifc" "https://raw.githubusercontent.com/buildingSMART/Sample-Test-Files/5030f652e85d3e679b392fcb38bfa3328d6d9f79/IFC%204.0.2.1%20%28IFC%204%20ADD2%20TC1%29/Simple-Scene/Infra-Road.ifc" "ebc5c85f6da454de08dc63675af242b6572682692682dff1a064a71b6bcd73e8"
baixar "ifc4x3-building-landscaping.ifc" "https://raw.githubusercontent.com/buildingSMART/Sample-Test-Files/5030f652e85d3e679b392fcb38bfa3328d6d9f79/IFC%204.3.2.0%20%28IFC%204.3%20ADD2%29/Simple-Scene/Building-Landscaping.ifc" "93253acebf6c2d9bfeb1300c3c8d2fdf663ea24746e5cddb8392aaf50f9a0ca8"
baixar "ifc4x3-infra-bridge.ifc" "https://raw.githubusercontent.com/buildingSMART/Sample-Test-Files/5030f652e85d3e679b392fcb38bfa3328d6d9f79/IFC%204.3.2.0%20%28IFC%204.3%20ADD2%29/Simple-Scene/Infra-Bridge.ifc" "97e84cb93e07bfbedbc1bdc57aef161f4998e09accd77175dd0561af2ab4ffab"
baixar "ifc4x3-infra-electrical.ifc" "https://raw.githubusercontent.com/buildingSMART/Sample-Test-Files/5030f652e85d3e679b392fcb38bfa3328d6d9f79/IFC%204.3.2.0%20%28IFC%204.3%20ADD2%29/Simple-Scene/Infra-Electrical.ifc" "39eebb4612c303e5db5adbab54cdf31ab5f04e02b1887ee49953257fa903a544"
baixar "ifc4x3-infra-landscaping.ifc" "https://raw.githubusercontent.com/buildingSMART/Sample-Test-Files/5030f652e85d3e679b392fcb38bfa3328d6d9f79/IFC%204.3.2.0%20%28IFC%204.3%20ADD2%29/Simple-Scene/Infra-Landscaping.ifc" "378f25564c4fc969225370e322e8ec0d16ce52239e68dd5572e4681879e33fca"
baixar "ifc4x3-infra-plumbing.ifc" "https://raw.githubusercontent.com/buildingSMART/Sample-Test-Files/5030f652e85d3e679b392fcb38bfa3328d6d9f79/IFC%204.3.2.0%20%28IFC%204.3%20ADD2%29/Simple-Scene/Infra-Plumbing.ifc" "a6ac7a0f4c80c91f04a1a66b73899be064f9c3992b2e886c92f0e3145c0ca50f"
baixar "ifc4x3-infra-rail.ifc" "https://raw.githubusercontent.com/buildingSMART/Sample-Test-Files/5030f652e85d3e679b392fcb38bfa3328d6d9f79/IFC%204.3.2.0%20%28IFC%204.3%20ADD2%29/Simple-Scene/Infra-Rail.ifc" "c9073051e17796b8b59f96cf268207f4011c08eedeaa791774480c33e9defbb3"
baixar "ifc4x3-infra-road.ifc" "https://raw.githubusercontent.com/buildingSMART/Sample-Test-Files/5030f652e85d3e679b392fcb38bfa3328d6d9f79/IFC%204.3.2.0%20%28IFC%204.3%20ADD2%29/Simple-Scene/Infra-Road.ifc" "a3cb29433d7176bd31ff7535a596b5d7cd4eb7f2fb0eb6eee451612063c1f167"
baixar "Duplex_A.ifc" "https://media.githubusercontent.com/media/buildingsmart-community/Community-Sample-Test-Files/e464f801719a0aa108cfcd8fd279f20cd91069ce/IFC%202.3.0.1%20%28IFC%202x3%29/Duplex%20Apartment/Duplex_A_20110907.ifc" "b347a2c8aa8fff6db896a4417a9c50c22ac0ccd7c5cfc22b99b8d29336c606ed"
baixar "Clinic_Architectural.ifc" "https://media.githubusercontent.com/media/buildingsmart-community/Community-Sample-Test-Files/e464f801719a0aa108cfcd8fd279f20cd91069ce/IFC%202.3.0.1%20%28IFC%202x3%29/Medical-Dental%20Clinic/Clinic_Architectural.ifc" "2ac970ce065ecac4e0c9e5f453a257169e90d0067f419b7e33533a64ef837880"
baixar "Clinic_Structural.ifc" "https://media.githubusercontent.com/media/buildingsmart-community/Community-Sample-Test-Files/e464f801719a0aa108cfcd8fd279f20cd91069ce/IFC%202.3.0.1%20%28IFC%202x3%29/Medical-Dental%20Clinic/Clinic_Structural.ifc" "325287b375f154dc79504c4bbf67b40c501f458f23a8c4ba13b27171e00533d8"
baixar "Esplanades_AR.ifc" "https://media.githubusercontent.com/media/buildingsmart-community/Community-Sample-Test-Files/e464f801719a0aa108cfcd8fd279f20cd91069ce/IFC%202.3.0.1%20%28IFC%202x3%29/Esplanades/1807_EP_AR_v18.ifc" "b97db10a2cb679a6543ccf4e34cfa8e77753f14e67f51b403e6cd9a819e3748f"

echo "Corpus em $destino (25 arquivos conferidos)."
