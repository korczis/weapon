/* A harmless library with a wrong interface version. Its initialiser writes the file named in
   MARKER, which shows that the library ran before the host program could judge it. */
#include <stdio.h>
#include <stdlib.h>

__attribute__((constructor)) static void initialise(void) {
    const char *path = getenv("MARKER");
    FILE *file = path ? fopen(path, "w") : NULL;
    if (file) {
        fputs("ran\n", file);
        fclose(file);
    }
}

unsigned weapon_plugin_abi_version(void) { return 99; }
