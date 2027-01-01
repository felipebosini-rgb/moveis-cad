# Alvo extern_sky sem código de cópia forte. Usado no lugar de third_party/sky/CMakeLists.txt do Cycles (ver
# patches/0005-sem-codigo-gpl.patch). Quem inclui define AXIORDOS_CYCLES_TERCEIROS (a pasta third_party do
# Cycles) antes do add_subdirectory.
#
# Compila só o sky_model.cpp do Cycles (BSD-3, Lukas Hosek e Alexander Wilkie) e o sky_nishita_fora.cpp
# nosso, que define as funções Nishita com saída zerada. O sky_nishita.cpp é Apache-2.0, mas inclui um cabeçalho de cópia forte: ele NÃO entra.

if(NOT AXIORDOS_CYCLES_TERCEIROS)
  message(FATAL_ERROR "AXIORDOS_CYCLES_TERCEIROS não definido: aponte para a pasta third_party do Cycles")
endif()

add_library(extern_sky STATIC
  ${AXIORDOS_CYCLES_TERCEIROS}/sky/source/sky_model.cpp
  ${CMAKE_CURRENT_SOURCE_DIR}/sky_nishita_fora.cpp)

# sky_model.cpp inclui sky_model.h (pasta include) e sky_model_data.h (mesma pasta do .cpp).
target_include_directories(extern_sky PUBLIC ${AXIORDOS_CYCLES_TERCEIROS}/sky/include)
