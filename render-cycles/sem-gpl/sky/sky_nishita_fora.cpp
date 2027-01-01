/* Substituto, sem código de cópia forte, das funções Nishita declaradas em third_party/sky/include/sky_model.h.
 *
 * Por que não fazem nada: o sky_nishita.cpp original é Apache-2.0, mas inclui um cabeçalho de cópia
 * forte, e não pode entrar no
 * executável. O programa não usa o nó Sky Nishita do Cycles: o céu vem de textura nossa, e o image_sky.cpp
 * só chama estas funções para esse nó. Por isso cada uma só zera a saída, no tamanho que o chamador usa:
 * se alguém ligar o nó, o céu sai preto, e não com um resultado errado.
 */
#include <cstddef>

#include "sky_model.h"

extern "C" {

/* Zera as linhas [start_y, end_y) de pixels. Cada pixel tem `stride` floats, largura `width`. */
void SKY_nishita_skymodel_precompute_texture(float *pixels,
                                             int stride,
                                             int start_y,
                                             int end_y,
                                             int width,
                                             int height,
                                             float sun_elevation,
                                             float altitude,
                                             float air_density,
                                             float dust_density,
                                             float ozone_density)
{
  (void)sun_elevation;
  (void)altitude;
  (void)air_density;
  (void)dust_density;
  (void)ozone_density;

  if (pixels == nullptr || stride <= 0 || width <= 0) {
    return;
  }
  int y_inicio = start_y < 0 ? 0 : start_y;
  int y_fim = end_y < height ? end_y : height;
  for (int y = y_inicio; y < y_fim; y++) {
    for (int x = 0; x < width; x++) {
      float *pixel = pixels + ((size_t)y * (size_t)width + (size_t)x) * (size_t)stride;
      for (int c = 0; c < stride; c++) {
        pixel[c] = 0.0f;
      }
    }
  }
}

/* Zera os dois pixels do sol (base e topo), 3 canais cada. */
void SKY_nishita_skymodel_precompute_sun(float sun_elevation,
                                         float angular_diameter,
                                         float altitude,
                                         float air_density,
                                         float dust_density,
                                         float *r_pixel_bottom,
                                         float *r_pixel_top)
{
  (void)sun_elevation;
  (void)angular_diameter;
  (void)altitude;
  (void)air_density;
  (void)dust_density;

  for (int c = 0; c < 3; c++) {
    if (r_pixel_bottom != nullptr) {
      r_pixel_bottom[c] = 0.0f;
    }
    if (r_pixel_top != nullptr) {
      r_pixel_top[c] = 0.0f;
    }
  }
}

}  /* extern "C" */
