#include <stdio.h>
#define GUARD
#define MAX_LEN 64
#define SQUARE(x) ((x) * (x))

typedef unsigned int uint;
typedef struct {
    int x;
    int y;
} Point;

struct Node {
    int value;
    struct Node *next;
};

enum Mode { READ, WRITE = 2 };

static int counter = 0;
extern const char *names[];

int add(int a, int b);

#ifdef DEBUG
void trace(const char *msg) {
    puts(msg);
}
#endif

static char *copy(const char *src,
                  size_t n)
{
    return 0;
}

int main(int argc, char **argv) {
    printf("%d", add(1, 2));
    return 0;
}
