class A {
    boolean m(int x, int y) {
        return x < 1000000 && y > 2000000 && x + y < 3000000 && x * y > 4000000 && x / y < 5
                       && x % y == 3 && (x & 0xFF) == (y & 0xFF) && (x | 0xFF) == (y | 0xFF)
                       && (x ^ 0xFF) == (y ^ 0xFF) && (x << 4) == (y >> 4);
    }
}
