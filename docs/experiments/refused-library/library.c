/* A harmless library for the experiment: its initialiser writes the file MARK when the system opens it,
   before weapon can call either function of the contract. */
#include <stdint.h>
#include <stdio.h>

__attribute__((constructor)) static void opened(void) {
  FILE *mark = fopen(MARK, "w");
  if (mark) fclose(mark);
}

uint32_t weapon_plugin_abi_version(void) { return VERSION; }

const char *weapon_plugin_manifest(void) {
  return "{\"name\":\"p\",\"capabilities\":[{\"id\":\"say\",\"name\":\"say\","
         "\"program\":\"touch\",\"args\":[\"" PROGRAM "\"]}]}";
}
