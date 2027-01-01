# axiordos-render: adaptador pequeno entre o Axiordos Arq e o Cycles.
#
# NÃO é um projeto CMake independente: é adicionado ao build do Cycles pelo patch
# `patches/0002-adicionar-axiordos-render.patch` (poucas linhas em src/app/CMakeLists.txt) e
# usa as variáveis e bibliotecas que o Cycles define ali (LIB e cycles_external_libraries_append).
# Ver render-cycles/README.md.

find_package(nlohmann_json REQUIRED)

add_executable(axiordos-render main.cpp glb.cpp)
target_include_directories(axiordos-render PRIVATE ${CMAKE_CURRENT_SOURCE_DIR} ${CMAKE_SOURCE_DIR}/src)
target_link_libraries(axiordos-render PRIVATE ${LIB} nlohmann_json::nlohmann_json)
target_compile_features(axiordos-render PRIVATE cxx_std_17)

# RUNPATH relativo: o binário da pasta distribuível (bin/) acha as bibliotecas em lib/, ao lado, sem o caminho
# da árvore de build. A árvore de build acha as mesmas bibliotecas por cycles/build/lib (links criados por
# construir_linux.sh). Sem isso o pacote depende de render-cycles/build, e a prova de pasta não seria prova.
set_target_properties(axiordos-render PROPERTIES
  BUILD_WITH_INSTALL_RPATH ON
  INSTALL_RPATH "\$ORIGIN/../lib"
  BUILD_RPATH "\$ORIGIN/../lib")
# Linux: RPATH (e não RUNPATH) vale também para as dependências indiretas (libexpat, libImath...), que de outro
# modo eram achadas só em /lib. Sem isso, o pacote não roda sozinho.
if(CMAKE_SYSTEM_NAME STREQUAL "Linux")
  target_link_options(axiordos-render PRIVATE "-Wl,--disable-new-dtags")
endif()

# Windows: caminhos em UTF-8 (argv e arquivos com acento, como C:\\Users\\João). O manifesto liga a
# página de código UTF-8 do processo; os arquivos são abertos por std::filesystem::u8path.
if(MSVC)
  target_sources(axiordos-render PRIVATE axiordos-render.manifest)
endif()

install(TARGETS axiordos-render DESTINATION ${CMAKE_INSTALL_PREFIX})
