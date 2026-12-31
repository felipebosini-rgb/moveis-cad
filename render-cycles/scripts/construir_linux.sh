#!/usr/bin/env bash
# Compila o axiordos-render (adaptador sobre o Cycles) no Linux (Ubuntu 24.04), do zero.
#
# Pré-requisitos (apt): build-essential cmake ninja-build git python3 pkg-config libembree-dev
#   libtbb-dev libopenexr-dev libimath-dev libopencolorio-dev libpugixml-dev libboost-dev
#   libboost-filesystem-dev libboost-thread-dev libboost-system-dev libboost-regex-dev
#   libjpeg-dev libpng-dev zlib1g-dev libopenjp2-7-dev libzstd-dev nlohmann-json3-dev
# (o libtiff-dev e o libopenimageio-dev do Ubuntu NÃO entram: ver "Licenças" no README)
#
# Resultado: $TRABALHO/cycles/build/bin/axiordos-render e $TRABALHO/deps (libtiff e OpenImageIO).
set -euo pipefail

RAIZ="$(cd "$(dirname "$0")/.." && pwd)"
TRABALHO="${TRABALHO:-$RAIZ/build}"
JOBS="${JOBS:-$(nproc)}"
CYCLES_TAG="${CYCLES_TAG:-v4.5.0}"   # Blender 4.5 LTS
OIIO_TAG="${OIIO_TAG:-v2.5.9.0}"
TIFF_TAG="${TIFF_TAG:-v4.7.1}"
DEPS="$TRABALHO/deps"
mkdir -p "$TRABALHO" "$DEPS"

# Trocar uma tag (CYCLES_TAG, OIIO_TAG, TIFF_TAG) com a pasta já existente refaz a parte afetada: o
# `clonar` confere a tag do que está na pasta, e as dependências guardam as versões em $DEPS/.versoes.
clonar() {  # clonar URL TAG PASTA
  if [ -d "$3/.git" ] && [ "$(git -C "$3" describe --tags --exact-match 2>/dev/null || true)" != "$2" ]; then
    echo "tag diferente em $3: clonando de novo ($2)"
    rm -rf "$3"
  fi
  if [ ! -d "$3/.git" ]; then git clone --depth 1 --branch "$2" "$1" "$3"; fi
}
VERSOES="tiff=$TIFF_TAG oiio=$OIIO_TAG"
if [ -f "$DEPS/.versoes" ] && [ "$(cat "$DEPS/.versoes")" != "$VERSOES" ]; then
  echo "versões das dependências mudaram: refazendo libtiff e OpenImageIO"
  rm -rf "$DEPS" "$TRABALHO/src-tiff" "$TRABALHO/src-oiio"
  mkdir -p "$DEPS"
fi

# 1. libtiff sem JBIG, LZMA, ZSTD, WebP, LERC e libdeflate. O libtiff do Ubuntu carrega o libjbig0, que é
#    GPL-2+ (JBIG-KIT); compilar o nosso sem esses codecs tira a GPL do binário final.
if [ ! -f "$DEPS/lib/libtiff.so" ]; then
  clonar https://gitlab.com/libtiff/libtiff.git "$TIFF_TAG" "$TRABALHO/src-tiff"
  cmake -S "$TRABALHO/src-tiff" -B "$TRABALHO/src-tiff/build" -G Ninja -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_INSTALL_PREFIX="$DEPS" -DBUILD_SHARED_LIBS=ON \
    -Dtiff-tools=OFF -Dtiff-tests=OFF -Dtiff-contrib=OFF -Dtiff-docs=OFF -Dtiff-opengl=OFF -Dcxx=OFF \
    -Djbig=OFF -Dlzma=OFF -Dzstd=OFF -Dwebp=OFF -Dlerc=OFF -Dlibdeflate=OFF -Djpeg12=OFF -Dold-jpeg=OFF \
    -Dpixarlog=OFF -Djpeg=ON -Dzlib=ON
  cmake --build "$TRABALHO/src-tiff/build" -j"$JOBS"
  cmake --install "$TRABALHO/src-tiff/build"
fi

# 2. OpenImageIO mínima (só PNG, JPEG, TIFF, EXR): sem ffmpeg, OpenCV, GDAL, LibRaw etc.
#    O OpenImageIO do Ubuntu puxa 262 bibliotecas dinâmicas; esta, cerca de 25.
if [ ! -f "$DEPS/lib/libOpenImageIO.so" ]; then
  clonar https://github.com/AcademySoftwareFoundation/OpenImageIO.git "$OIIO_TAG" "$TRABALHO/src-oiio"
  cmake -S "$TRABALHO/src-oiio" -B "$TRABALHO/src-oiio/build" -G Ninja -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_INSTALL_PREFIX="$DEPS" -DCMAKE_PREFIX_PATH="$DEPS" -DTIFF_ROOT="$DEPS" \
    -DCMAKE_INSTALL_RPATH="\$ORIGIN;$DEPS/lib" \
    -DUSE_PYTHON=OFF -DUSE_QT=OFF -DUSE_OPENGL=OFF -DUSE_FFMPEG=OFF -DUSE_OPENCV=OFF -DUSE_FREETYPE=OFF \
    -DUSE_GIF=OFF -DUSE_LIBRAW=OFF -DUSE_OPENJPEG=OFF -DUSE_WEBP=OFF -DUSE_DCMTK=OFF -DUSE_PTEX=OFF \
    -DUSE_NUKE=OFF -DUSE_TBB=OFF -DOIIO_BUILD_TESTS=OFF -DOIIO_BUILD_TOOLS=OFF -DINSTALL_DOCS=OFF \
    -DBUILD_DOCS=OFF -DSTOP_ON_WARNING=OFF
  cmake --build "$TRABALHO/src-oiio/build" -j"$JOBS"
  cmake --install "$TRABALHO/src-oiio/build"
fi

echo "$VERSOES" > "$DEPS/.versoes"

# 3. A configuração CMake do OpenColorIO do Ubuntu calcula caminhos errados (aponta para /include);
#    este "shim" declara o alvo na mão, com a versão que o pacote tem.
OCIO_SHIM="$TRABALHO/ocio-shim"
mkdir -p "$OCIO_SHIM"
OCIO_VERSAO="$(pkg-config --modversion OpenColorIO)"
cat > "$OCIO_SHIM/OpenColorIOConfig.cmake" <<CMAKE
add_library(OpenColorIO::OpenColorIO SHARED IMPORTED)
set_target_properties(OpenColorIO::OpenColorIO PROPERTIES
  IMPORTED_LOCATION "$(pkg-config --variable=libdir OpenColorIO)/libOpenColorIO.so"
  INTERFACE_INCLUDE_DIRECTORIES "$(pkg-config --variable=includedir OpenColorIO)")
set(OpenColorIO_FOUND TRUE)
set(OpenColorIO_VERSION $OCIO_VERSAO)
CMAKE
cat > "$OCIO_SHIM/OpenColorIOConfigVersion.cmake" <<CMAKE
set(PACKAGE_VERSION $OCIO_VERSAO)
set(PACKAGE_VERSION_COMPATIBLE TRUE)
CMAKE

# 4. Cycles na versão fixada, com os dois patches nossos.
clonar https://github.com/blender/cycles.git "$CYCLES_TAG" "$TRABALHO/cycles"
cd "$TRABALHO/cycles"
for p in "$RAIZ"/patches/*.patch; do
  if git apply --reverse --check "$p" >/dev/null 2>&1; then
    echo "patch já aplicado: $(basename "$p")"
  else
    git apply --check "$p"
    git apply "$p"
    echo "patch aplicado: $(basename "$p")"
  fi
done

# 5. Build: só CPU, sem OSL/OpenVDB/OpenSubdiv/Alembic/USD/OIDN/CUDA/OptiX/HIP (a prova de conceito é
#    CPU; OIDN e as placas de vídeo entram nas etapas seguintes da fase C).
cmake -S . -B build -G Ninja -DCMAKE_BUILD_TYPE=Release \
  -DWITH_LIBS_PRECOMPILED=OFF -DOpenColorIO_DIR="$OCIO_SHIM" \
  -DCMAKE_PREFIX_PATH="$DEPS" -DOpenImageIO_ROOT="$DEPS" \
  -DWITH_CYCLES_OSL=OFF -DWITH_CYCLES_OPENVDB=OFF -DWITH_CYCLES_NANOVDB=OFF -DWITH_CYCLES_OPENSUBDIV=OFF \
  -DWITH_CYCLES_ALEMBIC=OFF -DWITH_CYCLES_USD=OFF -DWITH_CYCLES_HYDRA_RENDER_DELEGATE=OFF \
  -DWITH_CYCLES_OPENIMAGEDENOISE=OFF -DWITH_CYCLES_DEVICE_CUDA=OFF -DWITH_CYCLES_DEVICE_OPTIX=OFF \
  -DWITH_CYCLES_DEVICE_HIP=OFF -DAXIORDOS_ADAPTADOR_DIR="$RAIZ/adaptador"
cmake --build build --target axiordos-render -j"$JOBS"

echo
echo "pronto: $TRABALHO/cycles/build/bin/axiordos-render"
