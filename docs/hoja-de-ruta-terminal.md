# Hoja de ruta: funciones de terminal profesional / Terminal roadmap

OpenDesk Terminal es personal y local, solo para su propietario, sin
distribución. Esta hoja ordena qué funciones tipo Bloomberg tienen
sentido para su uso —aprender mercados, EE. UU. + cripto + macro, ciclo
económico— con fuentes gratuitas, y cuáles no son viables gratis.
*Personal, local, owner-only. What a Bloomberg-style terminal offers,
what already exists here, and what free sources can honestly support.*

## Ya tiene / Already here

- Modos Investigación y Gráficos con estado compartido; heatmap por
  mercado/sector, screener, watchlists, buscador universal.
- Gráficos múltiples, dibujos, indicadores, Pine/Luau/JS aislados,
  fórmulas y ratios, índice propio, alertas, replay, paper trading.
- Procedencia visible (fuente, retraso, licencia) por instrumento.
- Cripto en tiempo real por exchange (sin clave); acciones EE. UU. con
  la fuente disponible etiquetada como no oficial si lo es.
- Macro EE. UU.: base histórica local `history.db` con 99 series FRED
  (vintages, actualización automática, exportación personal), curva de
  tipos y panel de ciclo en Investigación.
- Fundamentales SEC EDGAR sin clave en Investigación.
- Europa sin clave: 74 series BCE/Eurostat/INE/Banco de España en la base local (tipos,
  curvas, euríbor, M1/M2/M3, crédito, balance del Eurosistema;
  inflación y subyacente, actividad, confianza, empleo, fiscal,
  sector exterior, vivienda y morosidad de eurozona y España).
- Calendario económico: próximas fechas de publicación EE. UU. (FRED).
- Catálogo de fuentes en Ajustes → Proveedores de datos, con estado
  real de conexión/sincronización por fuente.
- Interfaz en español por defecto, conmutador ES/EN en la barra
  superior y selector completo en Ajustes.

## Siguiente, por orden / Next, in order

1. **Amplitud de mercado** (breadth): % de valores sobre su media,
   nuevos máximos/mínimos desde el universo del heatmap. Sin fuente
   nueva; cálculo local sobre precios ya pedidos, con retraso visible.
   CoinGecko (clave guardada) daría la amplitud cripto agregada.
2. **Más ciclo**: ampliar el catálogo hacia 100+ métricas (vivienda,
   crédito al consumo, inventarios, encuestas regionales Fed) y
   eventos históricos (recesiones sombreadas en gráficos macro).
3. **Resultados (earnings)**: calendario y sorpresas desde SEC/fuentes
   gratuitas con retraso etiquetado; estimaciones de analistas no.
4. **Renta fija**: bonos del Tesoro por vencimiento ya en la curva;
   spreads corporativos con historia larga (Baa) ya catalogados.
5. **Scripts Pine prioritarios** del propietario: probar y corregir
   equivalencias concretas.
6. **Alertas con el PC apagado**: exige un servicio externo; decisión
   pendiente, no antes de necesitarlo de verdad.

## Fuera por decisión del propietario / Out by owner decision

- Noticias: no hacen falta. Ni titulares en tiempo real ni RSS.
- Mensajería entre profesionales: no hace falta.
- Ejecución de órdenes: no hace falta; análisis y paper trading.
  Lo importante es research, datos e información.

## No viable gratis (sin humo) / Not honestly free

- Transcripciones y datos propietarios de terminal: de pago.
- Datos consolidados en tiempo real de acciones/opciones/futuros:
  licencias de bolsa; lo gratuito va retrasado o por venue, etiquetado.
- Estimaciones y recomendaciones de analistas (consenso): de pago.
- Consenso de analistas y datos de posicionamiento institucional:
  de pago o con retraso largo; se etiqueta lo que haya.

*Sources stay free and labelled; anything delayed says so on screen.*
