/* Operações atômicas do processador usadas pelo Cycles (CPU), escritas por nós.
 *
 * Substituem third_party/atomic do Cycles, que tem cabeçalho de cópia forte (não entra no que
 * entregamos). Só estão aqui as funções que src/ usa no caminho da CPU: util/atomic.h, util/stats.h,
 * kernel/film/cryptomatte_passes.h, kernel/film/write.h e kernel/integrator/state_util.h. Os blocos de
 * GPU (Metal, CUDA, HIP, oneAPI) não usam este arquivo.
 *
 * Convenção do Blender, que o Cycles espera:
 *   - add_and_fetch e sub_and_fetch devolvem o valor NOVO;
 *   - fetch_and_* e cas devolvem o valor ANTERIOR; o máximo devolve o anterior.
 *
 * Não inclui nenhum outro cabeçalho do Cycles. GCC e Clang usam __atomic_* com __ATOMIC_SEQ_CST; o MSVC
 * (x64) usa as funções _Interlocked* de <intrin.h>. O float é lido e trocado pelos seus 32 bits: a
 * comparação é pelos BITS, então NaN e -0.0 não fazem o laço girar para sempre.
 */
#pragma once

#include <cassert>  /* util/stats.h usa assert só por vir daqui (o original do Blender também incluía) */
#include <cstddef>
#include <cstdint>
#include <cstring>

#if defined(_MSC_VER) && !defined(__clang__)
#  include <intrin.h>
#  define AXIORDOS_ATOMIC_MSVC 1
static_assert(sizeof(void *) == 8, "o atomic_ops.h do MSVC é só para x64");
#endif

/* Toda função deste arquivo é static, com always_inline (__forceinline no MSVC). O mesmo cabeçalho entra em
 * unidades compiladas para SSE4.2 e para AVX2: com ligação externa, o ligador pode ficar com a cópia AVX2 e o
 * programa fechar em processador mais antigo. Por isso não pode ser só `inline`. */
#if defined(AXIORDOS_ATOMIC_MSVC)
#  define AXIORDOS_INLINE static __forceinline
#else
#  define AXIORDOS_INLINE static inline __attribute__((always_inline))
#endif

/* Primitivas sobre 32 e 64 bits. Cada uma devolve o valor que estava na memória ANTES da operação. */

AXIORDOS_INLINE uint32_t axiordos_carrega32(uint32_t *p)
{
#ifdef AXIORDOS_ATOMIC_MSVC
  return (uint32_t)_InterlockedOr(reinterpret_cast<volatile long *>(p), 0);
#else
  return __atomic_load_n(p, __ATOMIC_SEQ_CST);
#endif
}

AXIORDOS_INLINE uint32_t axiordos_soma32(uint32_t *p, uint32_t x)
{
#ifdef AXIORDOS_ATOMIC_MSVC
  return (uint32_t)_InterlockedExchangeAdd(reinterpret_cast<volatile long *>(p), (long)x);
#else
  return __atomic_fetch_add(p, x, __ATOMIC_SEQ_CST);
#endif
}

AXIORDOS_INLINE uint32_t axiordos_ou32(uint32_t *p, uint32_t x)
{
#ifdef AXIORDOS_ATOMIC_MSVC
  return (uint32_t)_InterlockedOr(reinterpret_cast<volatile long *>(p), (long)x);
#else
  return __atomic_fetch_or(p, x, __ATOMIC_SEQ_CST);
#endif
}

/* Troca *p por `novo` se *p for `esperado`. Devolve o valor que estava em *p (igual a `esperado` se trocou). */
AXIORDOS_INLINE uint32_t axiordos_cas32(uint32_t *p, uint32_t esperado, uint32_t novo)
{
#ifdef AXIORDOS_ATOMIC_MSVC
  return (uint32_t)_InterlockedCompareExchange(
      reinterpret_cast<volatile long *>(p), (long)novo, (long)esperado);
#else
  __atomic_compare_exchange_n(p, &esperado, novo, false, __ATOMIC_SEQ_CST, __ATOMIC_SEQ_CST);
  return esperado;
#endif
}

AXIORDOS_INLINE size_t axiordos_carrega64(size_t *p)
{
#ifdef AXIORDOS_ATOMIC_MSVC
  return (size_t)_InterlockedCompareExchange64(reinterpret_cast<volatile __int64 *>(p), 0, 0);
#else
  return __atomic_load_n(p, __ATOMIC_SEQ_CST);
#endif
}

AXIORDOS_INLINE size_t axiordos_soma64(size_t *p, size_t x)
{
#ifdef AXIORDOS_ATOMIC_MSVC
  return (size_t)_InterlockedExchangeAdd64(reinterpret_cast<volatile __int64 *>(p), (__int64)x);
#else
  return __atomic_fetch_add(p, x, __ATOMIC_SEQ_CST);
#endif
}

AXIORDOS_INLINE size_t axiordos_cas64(size_t *p, size_t esperado, size_t novo)
{
#ifdef AXIORDOS_ATOMIC_MSVC
  return (size_t)_InterlockedCompareExchange64(
      reinterpret_cast<volatile __int64 *>(p), (__int64)novo, (__int64)esperado);
#else
  __atomic_compare_exchange_n(p, &esperado, novo, false, __ATOMIC_SEQ_CST, __ATOMIC_SEQ_CST);
  return esperado;
#endif
}

/* Os 32 bits de um float, sem union. */
AXIORDOS_INLINE uint32_t axiordos_bits_de_float(float valor)
{
  uint32_t bits;
  std::memcpy(&bits, &valor, sizeof(bits));
  return bits;
}

AXIORDOS_INLINE float axiordos_float_de_bits(uint32_t bits)
{
  float valor;
  std::memcpy(&valor, &bits, sizeof(valor));
  return valor;
}

/* Funções que o Cycles chama. */

/* *p += x, em float. Devolve o valor novo. */
AXIORDOS_INLINE float atomic_add_and_fetch_fl(float *p, float x)
{
  uint32_t *bits = reinterpret_cast<uint32_t *>(p);
  uint32_t antigo = axiordos_carrega32(bits);
  for (;;) {
    float novo = axiordos_float_de_bits(antigo) + x;
    uint32_t visto = axiordos_cas32(bits, antigo, axiordos_bits_de_float(novo));
    if (visto == antigo) {
      return novo;
    }
    antigo = visto;
  }
}

/* Se *p tem os mesmos bits de `antigo`, põe `novo`. Devolve o valor que estava em *p. */
AXIORDOS_INLINE float atomic_cas_float(float *p, float antigo, float novo)
{
  uint32_t visto = axiordos_cas32(reinterpret_cast<uint32_t *>(p),
                                  axiordos_bits_de_float(antigo),
                                  axiordos_bits_de_float(novo));
  return axiordos_float_de_bits(visto);
}

/* size_t: soma e subtração devolvem o valor novo. */
AXIORDOS_INLINE size_t atomic_add_and_fetch_z(size_t *p, size_t x)
{
  return axiordos_soma64(p, x) + x;
}

AXIORDOS_INLINE size_t atomic_sub_and_fetch_z(size_t *p, size_t x)
{
  return axiordos_soma64(p, 0 - x) - x;
}

/* *p = máximo entre *p e x. Devolve o valor que estava em *p antes. */
AXIORDOS_INLINE size_t atomic_fetch_and_update_max_z(size_t *p, size_t x)
{
  size_t antigo = axiordos_carrega64(p);
  while (x > antigo) {
    size_t visto = axiordos_cas64(p, antigo, x);
    if (visto == antigo) {
      return antigo;
    }
    antigo = visto;
  }
  return antigo;
}

/* Inteiro de 32 bits (int ou uint32_t). Devolve o valor ANTERIOR. Com x = -1, é o decremento. */
template<typename T> AXIORDOS_INLINE T atomic_fetch_and_add_uint32(T *p, int x)
{
  static_assert(sizeof(T) == 4, "atomic_fetch_and_add_uint32 é para inteiros de 32 bits");
  return static_cast<T>(
      axiordos_soma32(reinterpret_cast<uint32_t *>(p), static_cast<uint32_t>(x)));
}

template<typename T> AXIORDOS_INLINE T atomic_fetch_and_sub_uint32(T *p, int x)
{
  static_assert(sizeof(T) == 4, "atomic_fetch_and_sub_uint32 é para inteiros de 32 bits");
  return static_cast<T>(
      axiordos_soma32(reinterpret_cast<uint32_t *>(p), 0u - static_cast<uint32_t>(x)));
}

template<typename T> AXIORDOS_INLINE T atomic_fetch_and_or_uint32(T *p, int x)
{
  static_assert(sizeof(T) == 4, "atomic_fetch_and_or_uint32 é para inteiros de 32 bits");
  return static_cast<T>(axiordos_ou32(reinterpret_cast<uint32_t *>(p), static_cast<uint32_t>(x)));
}

/* Inteiro de 32 bits sem sinal ou com sinal (path_trace.cpp usa com contador unsigned). Devolve o NOVO. */
template<typename T, typename U> AXIORDOS_INLINE T atomic_add_and_fetch_u(T *p, U x)
{
  static_assert(sizeof(T) == 4, "atomic_add_and_fetch_u é para inteiros de 32 bits");
  const uint32_t soma = static_cast<uint32_t>(x);
  return static_cast<T>(axiordos_soma32(reinterpret_cast<uint32_t *>(p), soma) + soma);
}
