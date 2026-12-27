/*
 * openviking-launcher — shell-free PID 1 supervisor and Landlock sandbox for
 * the hardened OpenViking container.
 *
 * Modes:
 *   (default)                 apply Landlock + NNP, fork/exec openviking-server,
 *                             forward signals, reap children
 *   --healthcheck             raw HTTP GET /health on 127.0.0.1:<port>
 *   --sandbox-exec <argv...>  apply the production Landlock domain and exec
 *   --self-test               apply the domain and print basic observations
 *
 * Build: musl-gcc -static -O2 -Wall -Wextra -s -o openviking-launcher launcher.c
 */
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/prctl.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/types.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#ifndef __NR_landlock_create_ruleset
#define __NR_landlock_create_ruleset 444
#endif
#ifndef __NR_landlock_add_rule
#define __NR_landlock_add_rule 445
#endif
#ifndef __NR_landlock_restrict_self
#define __NR_landlock_restrict_self 446
#endif

#define LL_CREATE_RULESET_VERSION (1U << 0)
#define LL_RULE_PATH_BENEATH 1

#define LL_FS_EXECUTE (1ULL << 0)
#define LL_FS_WRITE_FILE (1ULL << 1)
#define LL_FS_READ_FILE (1ULL << 2)
#define LL_FS_READ_DIR (1ULL << 3)
#define LL_FS_REMOVE_DIR (1ULL << 4)
#define LL_FS_REMOVE_FILE (1ULL << 5)
#define LL_FS_MAKE_CHAR (1ULL << 6)
#define LL_FS_MAKE_DIR (1ULL << 7)
#define LL_FS_MAKE_REG (1ULL << 8)
#define LL_FS_MAKE_SOCK (1ULL << 9)
#define LL_FS_MAKE_FIFO (1ULL << 10)
#define LL_FS_MAKE_BLOCK (1ULL << 11)
#define LL_FS_MAKE_SYM (1ULL << 12)
#define LL_FS_REFER (1ULL << 13)
#define LL_FS_TRUNCATE (1ULL << 14)

struct ll_ruleset_attr {
    uint64_t handled_access_fs;
};

struct ll_path_beneath_attr {
    uint64_t allowed_access;
    int32_t parent_fd;
} __attribute__((packed));

static const char *SERVER_PATH = "/app/.venv/bin/openviking-server";
static const char *DEFAULT_CONFIG_PATH = "/app/.openviking/ov.conf";

static volatile sig_atomic_t g_stop_signal = 0;

static void on_stop_signal(int signum) { g_stop_signal = signum; }

static long landlock_abi(void) {
    errno = 0;
    return syscall(__NR_landlock_create_ruleset, NULL, (size_t)0,
                   LL_CREATE_RULESET_VERSION);
}

static int add_path_rule(int ruleset_fd, const char *path, uint64_t access) {
    int fd = open(path, O_PATH | O_CLOEXEC);
    if (fd < 0) {
        return errno == ENOENT ? 0 : -1;
    }
    struct stat st;
    if (fstat(fd, &st) != 0 || !S_ISDIR(st.st_mode)) {
        close(fd);
        return 0;
    }
    struct ll_path_beneath_attr rule;
    rule.allowed_access = access;
    rule.parent_fd = fd;
    long rc = syscall(__NR_landlock_add_rule, ruleset_fd, LL_RULE_PATH_BENEATH,
                      &rule, 0);
    int saved = errno;
    close(fd);
    if (rc != 0) {
        fprintf(stderr, "openviking-launcher: Landlock rule failed for %s: %s\n",
                path, strerror(saved));
        errno = saved;
        return -1;
    }
    return 0;
}

/*
 * Apply the production filesystem allowlist plus PR_SET_NO_NEW_PRIVS.
 * Filesystem rights 0..14 are handled; IOCTL_DEV, RESOLVE_UNIX and network
 * port rules are intentionally left unhandled so the operator-supplied
 * remote embedding/VLM endpoint and loopback stub remain reachable while the
 * host publish restricts ingress to 127.0.0.1:1933.
 */
static int apply_sandbox(void) {
    long abi = landlock_abi();
    if (abi < 1) {
        fprintf(stderr,
                "openviking-launcher: Landlock unavailable (abi=%ld errno=%s)\n",
                abi, strerror(errno));
        return -1;
    }

    uint64_t handled = LL_FS_EXECUTE | LL_FS_WRITE_FILE | LL_FS_READ_FILE |
                       LL_FS_READ_DIR | LL_FS_REMOVE_DIR | LL_FS_REMOVE_FILE |
                       LL_FS_MAKE_CHAR | LL_FS_MAKE_DIR | LL_FS_MAKE_REG |
                       LL_FS_MAKE_SOCK | LL_FS_MAKE_FIFO | LL_FS_MAKE_BLOCK |
                       LL_FS_MAKE_SYM;
    if (abi >= 2) {
        handled |= LL_FS_REFER;
    }
    if (abi >= 3) {
        handled |= LL_FS_TRUNCATE;
    }

    struct ll_ruleset_attr attr;
    memset(&attr, 0, sizeof(attr));
    attr.handled_access_fs = handled;
    int ruleset_fd =
        (int)syscall(__NR_landlock_create_ruleset, &attr, sizeof(attr), 0);
    if (ruleset_fd < 0) {
        fprintf(stderr, "openviking-launcher: landlock_create_ruleset failed: %s\n",
                strerror(errno));
        return -1;
    }

    const uint64_t read_only =
        LL_FS_READ_FILE | LL_FS_READ_DIR;
    const uint64_t read_exec =
        LL_FS_READ_FILE | LL_FS_READ_DIR | LL_FS_EXECUTE;
    uint64_t read_write = LL_FS_READ_FILE | LL_FS_READ_DIR |
                          LL_FS_WRITE_FILE | LL_FS_REMOVE_FILE |
                          LL_FS_REMOVE_DIR | LL_FS_MAKE_REG | LL_FS_MAKE_DIR |
                          LL_FS_MAKE_FIFO | LL_FS_MAKE_SOCK | LL_FS_MAKE_SYM;
    if (handled & LL_FS_REFER) {
        read_write |= LL_FS_REFER;
    }
    if (handled & LL_FS_TRUNCATE) {
        read_write |= LL_FS_TRUNCATE;
    }
    /* Devices under /dev need read/write/truncate, not execution or creation. */
    uint64_t dev_write = LL_FS_READ_FILE | LL_FS_WRITE_FILE | LL_FS_READ_DIR;
    if (handled & LL_FS_TRUNCATE) {
        dev_write |= LL_FS_TRUNCATE;
    }

    /* Read + execute: runtime, Python venv, system binaries/libraries, git. */
    const char *exec_paths[] = {"/usr", "/lib", "/lib64", "/app/.venv", NULL};
    for (int i = 0; exec_paths[i]; i++) {
        if (add_path_rule(ruleset_fd, exec_paths[i], read_exec) != 0) {
            close(ruleset_fd);
            return -1;
        }
    }
    /* Read-only: config, certs, proc/sys, app tree and mounted helper/config dirs. */
    const char *ro_paths[] = {"/etc", "/proc", "/sys", "/app", "/run/ov-accept",
                              "/run/secrets", NULL};
    for (int i = 0; ro_paths[i]; i++) {
        if (add_path_rule(ruleset_fd, ro_paths[i], read_only) != 0) {
            close(ruleset_fd);
            return -1;
        }
    }
    /* Read-write: data volume, temp, default config state, devices. */
    const char *rw_paths[] = {"/data", "/tmp", "/app/.openviking", NULL};
    for (int i = 0; rw_paths[i]; i++) {
        if (add_path_rule(ruleset_fd, rw_paths[i], read_write) != 0) {
            close(ruleset_fd);
            return -1;
        }
    }
    if (add_path_rule(ruleset_fd, "/dev", dev_write) != 0) {
        close(ruleset_fd);
        return -1;
    }

    if (prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0) {
        fprintf(stderr, "openviking-launcher: PR_SET_NO_NEW_PRIVS failed: %s\n",
                strerror(errno));
        close(ruleset_fd);
        return -1;
    }
    if (syscall(__NR_landlock_restrict_self, ruleset_fd, 0) != 0) {
        fprintf(stderr, "openviking-launcher: landlock_restrict_self failed: %s\n",
                strerror(errno));
        close(ruleset_fd);
        return -1;
    }
    close(ruleset_fd);
    return 0;
}

static int resolve_port(void) {
    const char *env_port = getenv("OPENVIKING_SERVER_PORT");
    if (env_port && env_port[0] != '\0') {
        char *end = NULL;
        long port = strtol(env_port, &end, 10);
        if (end && *end == '\0' && port >= 1 && port <= 65535) {
            return (int)port;
        }
        fprintf(stderr,
                "openviking-launcher: invalid OPENVIKING_SERVER_PORT=%s\n",
                env_port);
        return -1;
    }

    const char *cfg = getenv("OPENVIKING_CONFIG_FILE");
    if (!cfg || cfg[0] == '\0') {
        cfg = DEFAULT_CONFIG_PATH;
    }
    FILE *f = fopen(cfg, "rb");
    if (f) {
        size_t cap = 1024 * 1024;
        char *buf = malloc(cap);
        if (buf) {
            size_t n = fread(buf, 1, cap - 1, f);
            buf[n] = '\0';
            const char *server = strstr(buf, "\"server\"");
            if (server) {
                const char *port_key = strstr(server, "\"port\"");
                if (port_key) {
                    const char *colon = strchr(port_key + 6, ':');
                    if (colon) {
                        char *end = NULL;
                        long port = strtol(colon + 1, &end, 10);
                        if (end && end != colon + 1 && port >= 1 && port <= 65535) {
                            free(buf);
                            fclose(f);
                            return (int)port;
                        }
                    }
                }
            }
            free(buf);
        }
        fclose(f);
    }
    return 1933;
}

static int run_healthcheck(void) {
    int port = resolve_port();
    if (port < 0) {
        return 1;
    }
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    if (fd < 0) {
        return 1;
    }
    struct timeval tv;
    tv.tv_sec = 3;
    tv.tv_usec = 0;
    setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &tv, sizeof(tv));
    setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &tv, sizeof(tv));

    struct sockaddr_in addr;
    memset(&addr, 0, sizeof(addr));
    addr.sin_family = AF_INET;
    addr.sin_port = htons((uint16_t)port);
    addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    if (connect(fd, (struct sockaddr *)&addr, sizeof(addr)) != 0) {
        close(fd);
        return 1;
    }
    char req[256];
    int reqlen = snprintf(req, sizeof(req),
                          "GET /health HTTP/1.0\r\nHost: 127.0.0.1\r\n"
                          "Connection: close\r\n\r\n");
    if (reqlen <= 0 || write(fd, req, (size_t)reqlen) != reqlen) {
        close(fd);
        return 1;
    }
    char resp[512];
    ssize_t n = read(fd, resp, sizeof(resp) - 1);
    close(fd);
    if (n <= 0) {
        return 1;
    }
    resp[n] = '\0';
    int status = 0;
    if (sscanf(resp, "HTTP/%*d.%*d %d", &status) != 1) {
        return 1;
    }
    return (status >= 200 && status < 300) ? 0 : 1;
}

static int read_status_field(const char *key, char *out, size_t outsz) {
    FILE *f = fopen("/proc/self/status", "r");
    if (!f) {
        return -1;
    }
    char line[512];
    size_t klen = strlen(key);
    int found = -1;
    while (fgets(line, sizeof(line), f)) {
        if (strncmp(line, key, klen) == 0) {
            char *p = line + klen;
            while (*p == ' ' || *p == '\t') {
                p++;
            }
            size_t len = strlen(p);
            while (len > 0 && (p[len - 1] == '\n' || p[len - 1] == '\r' ||
                               p[len - 1] == ' ' || p[len - 1] == '\t')) {
                p[--len] = '\0';
            }
            snprintf(out, outsz, "%s", p);
            found = 0;
            break;
        }
    }
    fclose(f);
    return found;
}

static int run_self_test(void) {
    if (apply_sandbox() != 0) {
        return 1;
    }
    char cap[64] = "", nnp[32] = "", seccomp[32] = "", filters[32] = "";
    read_status_field("CapEff:", cap, sizeof(cap));
    read_status_field("NoNewPrivs:", nnp, sizeof(nnp));
    read_status_field("Seccomp:", seccomp, sizeof(seccomp));
    read_status_field("Seccomp_filters:", filters, sizeof(filters));
    long abi = landlock_abi();
    int caps_zero = 1;
    for (const char *p = cap; *p; p++) {
        if (*p != '0') {
            caps_zero = 0;
            break;
        }
    }
    printf("{\"uid\":%ld,\"euid\":%ld,\"cap_eff\":\"%s\",\"no_new_privs\":%s,"
           "\"seccomp\":%s,\"seccomp_filters\":%s,\"landlock_abi\":%ld,"
           "\"cap_eff_zero\":%s}\n",
           (long)getuid(), (long)geteuid(), cap, nnp[0] ? nnp : "null",
           seccomp[0] ? seccomp : "null", filters[0] ? filters : "null", abi,
           caps_zero ? "true" : "false");
    return (getuid() != 0 && geteuid() != 0 && caps_zero &&
            strcmp(nnp, "1") == 0 && strcmp(seccomp, "2") == 0 && abi > 0)
               ? 0
               : 1;
}

static int run_supervisor(int argc, char **argv) {
    (void)argc;
    (void)argv;
    if (apply_sandbox() != 0) {
        return 1;
    }

    int server_port = resolve_port();
    if (server_port < 0) {
        return 1;
    }
    char port_buf[16];
    snprintf(port_buf, sizeof(port_buf), "%d", server_port);
    const char *server_host = getenv("OPENVIKING_SERVER_HOST");
    if (!server_host || server_host[0] == '\0') {
        server_host = "0.0.0.0";
    }

    struct sigaction sa;
    memset(&sa, 0, sizeof(sa));
    sa.sa_handler = on_stop_signal;
    sigemptyset(&sa.sa_mask);
    sa.sa_flags = 0; /* interrupt waitpid so signals are forwarded promptly */
    sigaction(SIGTERM, &sa, NULL);
    sigaction(SIGINT, &sa, NULL);
    sigaction(SIGQUIT, &sa, NULL);
    signal(SIGPIPE, SIG_IGN);

    pid_t child = fork();
    if (child < 0) {
        fprintf(stderr, "openviking-launcher: fork failed: %s\n", strerror(errno));
        return 1;
    }
    if (child == 0) {
        /* Restore default signal dispositions for the server. */
        signal(SIGTERM, SIG_DFL);
        signal(SIGINT, SIG_DFL);
        signal(SIGQUIT, SIG_DFL);
        char *const args[] = {"openviking-server", "--host", (char *)server_host,
                              "--port", port_buf, NULL};
        execv(SERVER_PATH, args);
        fprintf(stderr, "openviking-launcher: exec %s failed: %s\n", SERVER_PATH,
                strerror(errno));
        _exit(127);
    }

    int status = 0;
    int reaped_child = 0;
    int forwarded = 0;
    while (!reaped_child) {
        if (g_stop_signal != 0 && !forwarded) {
            kill(child, g_stop_signal);
            forwarded = 1;
        }
        pid_t r = waitpid(-1, &status, 0);
        if (r == child) {
            reaped_child = 1;
        } else if (r < 0) {
            if (errno == EINTR) {
                continue;
            }
            if (errno == ECHILD) {
                reaped_child = 1;
                status = 0;
            } else {
                break;
            }
        }
    }
    if (WIFEXITED(status)) {
        return WEXITSTATUS(status);
    }
    if (WIFSIGNALED(status)) {
        return 128 + WTERMSIG(status);
    }
    return 1;
}

static void usage(void) {
    fprintf(stderr,
            "usage: openviking-launcher [--healthcheck | --sandbox-exec "
            "<argv...> | --self-test]\n");
}

int main(int argc, char **argv) {
    if (argc >= 2) {
        if (strcmp(argv[1], "--healthcheck") == 0) {
            if (argc != 2) {
                usage();
                return 2;
            }
            return run_healthcheck();
        }
        if (strcmp(argv[1], "--self-test") == 0) {
            if (argc != 2) {
                usage();
                return 2;
            }
            return run_self_test();
        }
        if (strcmp(argv[1], "--sandbox-exec") == 0) {
            if (argc < 3) {
                usage();
                return 2;
            }
            if (apply_sandbox() != 0) {
                return 1;
            }
            execv(argv[2], &argv[2]);
            fprintf(stderr, "openviking-launcher: exec %s failed: %s\n", argv[2],
                    strerror(errno));
            return 127;
        }
        if (strcmp(argv[1], "--") == 0) {
            if (argc >= 3) {
                if (apply_sandbox() != 0) {
                    return 1;
                }
                execv(argv[2], &argv[2]);
                fprintf(stderr, "openviking-launcher: exec %s failed: %s\n",
                        argv[2], strerror(errno));
                return 127;
            }
        }
        usage();
        return 2;
    }
    return run_supervisor(argc, argv);
}
