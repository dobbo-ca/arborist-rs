;;;; constructs
#| block #| nested |# comment |#
(in-package #:cl-user)

(defpackage :demo
  (:use :cl)
  (:export #:run))

(defmacro with-twice ((var form) &body body)
  `(let ((,var (* 2 ,form))) ,@body))

(defun run (x &optional (y 1) &rest r &key z &aux w)
  "Docstring with \"quotes\"."
  (declare (type fixnum x) (ignore r))
  (loop for i from 0 below x by 2
        for j = (* i i) then (1+ j)
        when (evenp i) collect j into acc
        finally (return (values acc y z w))))

(defgeneric area (shape)
  (:documentation "Area."))

(defclass circle ()
  ((radius :initarg :radius :accessor radius :initform 1.5d0)))

(defmethod area ((c circle))
  (* pi (expt (radius c) 2)))

(defstruct (point (:conc-name pt-)) x y)

(defvar *count* #x1F)
(defparameter +ratio+ -3/4)
(defconstant +big+ 6.02e23)

#+sbcl (print #\Newline)
#-sbcl (print #\a)
(list #'car #(1 2 3) #*1010 #c(1 2) #p"/tmp/x" #.(+ 1 2) '|Odd Symbol| :key pkg:name pkg::internal)
(format t "~a~%" (lambda (a) (the integer a)))
(case *count* ((1 2) :low) (otherwise :high))
