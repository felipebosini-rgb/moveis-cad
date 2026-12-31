# Tríade do axiordos-render no Windows: a oficial x64-windows-release, com uma linha a mais (Embree).
# Tem o mesmo nome da oficial e entra por --overlay-triplets, só para este projeto.
#
# Defeito medido: o Embree 4.5.0 não terminou no vcpkg install em 56 min (Visual Studio 2026, run
# 52982698428) nem em 47 min (Visual Studio 2022, run 52991932032), enquanto o tbb leva 16 s e o hwloc 3 min.
# Hipótese, ainda não provada: a porta liga por padrão as variantes AVX-512 e APX, e é a compilação delas que
# não termina no MSVC. EMBREE_MAX_ISA=AVX2 faz o Embree compilar só até AVX2.
# O que se perde: o Embree não traz os caminhos AVX-512 e APX; em processador com AVX-512 ele usa o caminho AVX2.

set(VCPKG_TARGET_ARCHITECTURE x64)
set(VCPKG_CRT_LINKAGE dynamic)
set(VCPKG_LIBRARY_LINKAGE dynamic)
set(VCPKG_BUILD_TYPE release)
set(VCPKG_PROVIDED_FORTRAN ON)

if(PORT STREQUAL "embree")
  list(APPEND VCPKG_CMAKE_CONFIGURE_OPTIONS "-DEMBREE_MAX_ISA=AVX2")
endif()
