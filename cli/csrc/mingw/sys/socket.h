/* sys/socket.h for tower-app's Windows build (x86_64-pc-windows-gnu) only.
 *
 * agent-c/src/runtime/runtime.h includes <sys/socket.h> for socklen_t, in
 * the declaration of a function the app.toml parser never calls. MinGW-w64
 * has no such header; Winsock declares socklen_t. cli/build.rs puts this
 * directory first on the include path for that target and no other, so
 * the parser's files compile there unedited (cli/build.rs says why).
 */
#ifndef TOWER_APP_MINGW_SYS_SOCKET_H
#define TOWER_APP_MINGW_SYS_SOCKET_H
#include <winsock2.h>
#include <ws2tcpip.h>
#endif
