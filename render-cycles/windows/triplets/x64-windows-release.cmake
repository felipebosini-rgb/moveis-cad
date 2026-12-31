# Tríade do axiordos-render no Windows: a oficial x64-windows-release, com uma linha a mais (Embree).
# Tem o mesmo nome da oficial e entra por --overlay-triplets, só para este projeto.
#
# O Embree é lento no MSVC, não trava: até AVX2 ele passou de 168 de 272 arquivos em 27 min, sem erro.
# Os runs 52982698428 e 52991932032 foram cancelados aos 56 e 47 min achando que era travamento; não era.
# EMBREE_MAX_ISA=AVX2 fica para reduzir o tempo de compilação e o tamanho, não para corrigir um travamento.
# O que se perde: o Embree não traz os caminhos AVX-512 e APX; em processador com AVX-512 ele usa o caminho AVX2.
# A primeira compilação de cada versão é lenta; depois o binário vem do cache.

set(VCPKG_TARGET_ARCHITECTURE x64)
set(VCPKG_CRT_LINKAGE dynamic)
set(VCPKG_LIBRARY_LINKAGE dynamic)
set(VCPKG_BUILD_TYPE release)
set(VCPKG_PROVIDED_FORTRAN ON)

if(PORT STREQUAL "embree")
  list(APPEND VCPKG_CMAKE_CONFIGURE_OPTIONS "-DEMBREE_MAX_ISA=AVX2")
endif()
