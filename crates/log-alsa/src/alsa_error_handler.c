#include<stdarg.h>
#include<stdlib.h>
#include<stdio.h>
#include<alsa/asoundlib.h>

// defined on the rust side
extern void rust_handle_alsa_error(const char *message, int err);

// a little shim to handle the variadic arguments
extern void alsa_error_handler(const char *file, int line, const char *function, int err, const char *fmt, ...)
{
  char buffer[1024];
	va_list arg;
	va_start(arg, fmt);
  int written = snprintf(buffer, sizeof(buffer), "ALSA lib %s:%i:(%s) ", file, line, function);
	vsnprintf(buffer + written, sizeof(buffer) - written, fmt, arg);
  rust_handle_alsa_error(buffer, err);
	va_end(arg);
}

