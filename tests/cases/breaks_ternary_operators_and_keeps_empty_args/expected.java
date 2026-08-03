class A {
    void f(HttpStatus httpStatus, ResponseStatusException e) {
        if (e instanceof X) {
            httpStatus = HttpStatus.SERVICE_UNAVAILABLE;
        } else if (e instanceof Y) {
            businessCode = httpStatus.is5xxServerError()
                    ? Result.INTERNAL_ERROR_CODE
                    : httpStatus.value();
        }
    }
}
