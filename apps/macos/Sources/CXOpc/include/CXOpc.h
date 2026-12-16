#pragma once
// UTF-8 JSON. Release every returned response once with xm_free.
char *xm_call(const char *request);
void xm_free(char *response);
