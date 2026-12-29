#include <stdint.h>
enum e{A,B}; struct s{enum e a; enum e b; uint16_t c;};
int sum(const struct s*p){return p->a*100+p->b*10+p->c;}
float mul(float a,float b){return a*b;}
